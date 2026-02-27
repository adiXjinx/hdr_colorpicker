use anyhow::{anyhow, Context, Result};

#[derive(Debug, Clone)]
pub struct FrozenFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
    pub traditional_srgb: Option<Vec<[u8; 3]>>,
    pub is_hdr_path: bool,
}

impl FrozenFrame {
    pub fn sample(&self, x: i32, y: i32) -> Option<[f32; 4]> {
        if self.width == 0 || self.height == 0 {
            return None;
        }

        let cx = x.clamp(0, self.width.saturating_sub(1) as i32) as u32;
        let cy = y.clamp(0, self.height.saturating_sub(1) as i32) as u32;
        let idx = (cy * self.width + cx) as usize;
        self.pixels.get(idx).copied()
    }
}

pub struct WindowsGraphicsCapture;

#[cfg(target_os = "windows")]
impl WindowsGraphicsCapture {
    pub fn capture_primary_monitor_freeze() -> Result<FrozenFrame> {
        use std::thread;
        use std::time::Duration;

        use half::f16;
        use windows::core::Interface;
        use windows::core::factory;
        use windows::Graphics::Capture::GraphicsCaptureItem;
        use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Resource, ID3D11Texture2D,
        };
        use windows::Win32::Graphics::Dxgi::Common::{
            DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
        };
        use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
        use windows::Win32::System::WinRT::Direct3D11::{
            IDirect3DDxgiInterfaceAccess,
        };
        use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

        let monitor = {
            // SAFETY: Pure Win32 query for the primary monitor handle.
            unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
        };
        if monitor.is_invalid() {
            return Err(anyhow!("failed to resolve primary monitor"));
        }

        let (d3d_device, d3d_context) = create_d3d11_device()?;
        let direct3d_device = create_winrt_d3d_device(&d3d_device)?;

        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .context("failed to acquire GraphicsCaptureItem factory")?;

        let item: GraphicsCaptureItem = {
            // SAFETY: CreateForMonitor is the documented interop path for monitor capture items.
            unsafe { interop.CreateForMonitor(monitor) }
        }
        .context("failed to create capture item for primary monitor")?;

        let size = item.Size().context("failed to read capture item size")?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err(anyhow!(
                "capture item reported invalid dimensions: {}x{}",
                size.Width,
                size.Height
            ));
        }

        let (frame_pool, hdr_requested) = create_frame_pool_with_fallback(&direct3d_device, size)?;
        let session = frame_pool
            .CreateCaptureSession(&item)
            .context("failed to create WGC capture session")?;
        session
            .StartCapture()
            .context("failed to start WGC capture session")?;

        let mut frame = None;
        for _ in 0..120 {
            if let Ok(next) = frame_pool.TryGetNextFrame() {
                frame = Some(next);
                break;
            }
            thread::sleep(Duration::from_millis(8));
        }

        let frame = frame.context("timed out waiting for a capture frame")?;
        let content_size = frame.ContentSize().unwrap_or(size);
        let width = content_size.Width.max(0) as u32;
        let height = content_size.Height.max(0) as u32;
        if width == 0 || height == 0 {
            return Err(anyhow!("captured frame has invalid content size"));
        }

        let surface: IDirect3DSurface = frame.Surface().context("frame missing surface")?;
        let access: IDirect3DDxgiInterfaceAccess = surface
            .cast()
            .context("failed to cast surface to dxgi access interface")?;

        let source_texture: ID3D11Texture2D = {
            // SAFETY: WGC surface is backed by an IDXGI resource that supports this query.
            unsafe { access.GetInterface() }
        }
        .context("failed to resolve frame texture from captured surface")?;

        let mut src_desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: Valid texture descriptor read.
        unsafe {
            source_texture.GetDesc(&mut src_desc);
        }

        let mut staging_desc = src_desc;
        staging_desc.Usage = D3D11_USAGE_STAGING;
        staging_desc.BindFlags = 0;
        staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        staging_desc.MiscFlags = 0;
        staging_desc.MipLevels = 1;
        staging_desc.ArraySize = 1;

        let mut staging = None;
        // SAFETY: Descriptor is initialized and valid for a staging texture.
        unsafe {
            d3d_device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
        }
        let staging = staging.context("failed to create staging texture")?;
        let staging_resource: ID3D11Resource = staging
            .cast()
            .context("failed to cast staging texture to resource")?;
        let source_resource: ID3D11Resource = source_texture
            .cast()
            .context("failed to cast source texture to resource")?;

        // SAFETY: Both resources are valid textures on the same device.
        unsafe {
            d3d_context.CopyResource(&staging_resource, &source_resource);
        }

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        {
            // SAFETY: Reading subresource 0 of a staging texture with CPU_READ flag.
            unsafe {
                d3d_context.Map(&staging_resource, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            }
        }

        let decode_result = (|| {
            let mut pixels = Vec::with_capacity((width * height) as usize);
            let row_pitch = mapped.RowPitch as usize;
            let base_ptr = mapped.pData as *const u8;

            match src_desc.Format {
                DXGI_FORMAT_R16G16B16A16_FLOAT => {
                    for y in 0..height as usize {
                        let row = unsafe { base_ptr.add(y * row_pitch) };
                        for x in 0..width as usize {
                            let px = unsafe { row.add(x * 8) };

                            let r = f16::from_bits(u16::from_le_bytes([unsafe { *px }, unsafe { *px.add(1) }]))
                                .to_f32();
                            let g = f16::from_bits(u16::from_le_bytes([
                                unsafe { *px.add(2) },
                                unsafe { *px.add(3) },
                            ]))
                            .to_f32();
                            let b = f16::from_bits(u16::from_le_bytes([
                                unsafe { *px.add(4) },
                                unsafe { *px.add(5) },
                            ]))
                            .to_f32();
                            let a = f16::from_bits(u16::from_le_bytes([
                                unsafe { *px.add(6) },
                                unsafe { *px.add(7) },
                            ]))
                            .to_f32();

                            pixels.push([r, g, b, a]);
                        }
                    }

                    Ok(FrozenFrame {
                        width,
                        height,
                        pixels,
                        traditional_srgb: capture_primary_monitor_sdr_8bit()
                            .ok()
                            .and_then(|(w, h, sdr)| if w == width && h == height { Some(sdr) } else { None }),
                        is_hdr_path: true,
                    })
                }
                DXGI_FORMAT_B8G8R8A8_UNORM => {
                    let mut traditional_srgb = Vec::with_capacity((width * height) as usize);
                    for y in 0..height as usize {
                        let row = unsafe { base_ptr.add(y * row_pitch) };
                        for x in 0..width as usize {
                            let px = unsafe { row.add(x * 4) };
                            let b = unsafe { *px } as f32 / 255.0;
                            let g = unsafe { *px.add(1) } as f32 / 255.0;
                            let r = unsafe { *px.add(2) } as f32 / 255.0;
                            let a = unsafe { *px.add(3) } as f32 / 255.0;

                            traditional_srgb.push([
                                (r * 255.0).round() as u8,
                                (g * 255.0).round() as u8,
                                (b * 255.0).round() as u8,
                            ]);

                            pixels.push([
                                srgb_to_linear(r),
                                srgb_to_linear(g),
                                srgb_to_linear(b),
                                a,
                            ]);
                        }
                    }

                    Ok(FrozenFrame {
                        width,
                        height,
                        pixels,
                        traditional_srgb: Some(traditional_srgb),
                        is_hdr_path: false,
                    })
                }
                other => Err(anyhow!("unsupported capture texture format: {other:?}")),
            }
        })();

        // SAFETY: Matching unmap for successful map on the same subresource.
        unsafe {
            d3d_context.Unmap(&staging_resource, 0);
        }

        let _ = session.Close();
        let _ = frame_pool.Close();

        decode_result
            .map(|mut frame| {
                // If we requested HDR but got SDR source, preserve the source truth.
                if !hdr_requested {
                    frame.is_hdr_path = false;
                }
                frame
            })
            .context("failed to decode captured frame data")
    }
}

#[cfg(not(target_os = "windows"))]
impl WindowsGraphicsCapture {
    pub fn capture_primary_monitor_freeze() -> Result<FrozenFrame> {
        Err(anyhow!("Windows Graphics Capture is only supported on Windows"))
    }
}

#[cfg(target_os = "windows")]
fn capture_primary_monitor_sdr_8bit() -> Result<(u32, u32, Vec<[u8; 3]>)> {
    use std::thread;
    use std::time::Duration;

    use half::f16;
    use windows::core::factory;
    use windows::core::Interface;
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
    use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING, ID3D11Resource, ID3D11Texture2D,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    };
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

    let monitor = {
        // SAFETY: Pure Win32 query for the primary monitor handle.
        unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
    };
    if monitor.is_invalid() {
        return Err(anyhow!("failed to resolve primary monitor"));
    }

    let (d3d_device, d3d_context) = create_d3d11_device()?;
    let direct3d_device = create_winrt_d3d_device(&d3d_device)?;

    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .context("failed to acquire GraphicsCaptureItem factory")?;
    let item: GraphicsCaptureItem = {
        // SAFETY: CreateForMonitor is the documented interop path for monitor capture items.
        unsafe { interop.CreateForMonitor(monitor) }
    }
    .context("failed to create capture item for primary monitor")?;

    let size = item.Size().context("failed to read capture item size")?;
    let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &direct3d_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )
    .context("failed to create SDR frame pool")?;

    let session = frame_pool
        .CreateCaptureSession(&item)
        .context("failed to create SDR capture session")?;
    session
        .StartCapture()
        .context("failed to start SDR capture session")?;

    let mut frame = None;
    for _ in 0..120 {
        if let Ok(next) = frame_pool.TryGetNextFrame() {
            frame = Some(next);
            break;
        }
        thread::sleep(Duration::from_millis(8));
    }

    let frame = frame.context("timed out waiting for SDR frame")?;
    let content_size = frame.ContentSize().unwrap_or(size);
    let width = content_size.Width.max(0) as u32;
    let height = content_size.Height.max(0) as u32;
    if width == 0 || height == 0 {
        return Err(anyhow!("captured SDR frame has invalid content size"));
    }

    let surface: IDirect3DSurface = frame.Surface().context("SDR frame missing surface")?;
    let access: IDirect3DDxgiInterfaceAccess = surface
        .cast()
        .context("failed to cast SDR surface to dxgi access interface")?;
    let source_texture: ID3D11Texture2D = {
        // SAFETY: WGC surface is backed by an IDXGI resource that supports this query.
        unsafe { access.GetInterface() }
    }
    .context("failed to resolve SDR frame texture")?;

    let mut src_desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: Valid texture descriptor read.
    unsafe {
        source_texture.GetDesc(&mut src_desc);
    }

    let mut staging_desc = src_desc;
    staging_desc.Usage = D3D11_USAGE_STAGING;
    staging_desc.BindFlags = 0;
    staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    staging_desc.MiscFlags = 0;
    staging_desc.MipLevels = 1;
    staging_desc.ArraySize = 1;

    let mut staging = None;
    // SAFETY: Descriptor is initialized and valid for a staging texture.
    unsafe {
        d3d_device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
    }
    let staging = staging.context("failed to create SDR staging texture")?;
    let staging_resource: ID3D11Resource = staging
        .cast()
        .context("failed to cast SDR staging texture to resource")?;
    let source_resource: ID3D11Resource = source_texture
        .cast()
        .context("failed to cast SDR source texture to resource")?;

    // SAFETY: Both resources are valid textures on the same device.
    unsafe {
        d3d_context.CopyResource(&staging_resource, &source_resource);
    }

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: Reading subresource 0 of a staging texture with CPU_READ flag.
    unsafe {
        d3d_context.Map(&staging_resource, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
    }

    let decode_result = (|| {
        let mut pixels = Vec::with_capacity((width * height) as usize);
        let row_pitch = mapped.RowPitch as usize;
        let base_ptr = mapped.pData as *const u8;

        match src_desc.Format {
            DXGI_FORMAT_B8G8R8A8_UNORM => {
                for y in 0..height as usize {
                    let row = unsafe { base_ptr.add(y * row_pitch) };
                    for x in 0..width as usize {
                        let px = unsafe { row.add(x * 4) };
                        let b = unsafe { *px };
                        let g = unsafe { *px.add(1) };
                        let r = unsafe { *px.add(2) };
                        pixels.push([r, g, b]);
                    }
                }
                Ok((width, height, pixels))
            }
            DXGI_FORMAT_R16G16B16A16_FLOAT => {
                for y in 0..height as usize {
                    let row = unsafe { base_ptr.add(y * row_pitch) };
                    for x in 0..width as usize {
                        let px = unsafe { row.add(x * 8) };
                        let r = f16::from_bits(u16::from_le_bytes([unsafe { *px }, unsafe { *px.add(1) }]))
                            .to_f32();
                        let g = f16::from_bits(u16::from_le_bytes([
                            unsafe { *px.add(2) },
                            unsafe { *px.add(3) },
                        ]))
                        .to_f32();
                        let b = f16::from_bits(u16::from_le_bytes([
                            unsafe { *px.add(4) },
                            unsafe { *px.add(5) },
                        ]))
                        .to_f32();
                        let rr = (linear_to_srgb_channel_capture(r).clamp(0.0, 1.0) * 255.0).round() as u8;
                        let gg = (linear_to_srgb_channel_capture(g).clamp(0.0, 1.0) * 255.0).round() as u8;
                        let bb = (linear_to_srgb_channel_capture(b).clamp(0.0, 1.0) * 255.0).round() as u8;
                        pixels.push([rr, gg, bb]);
                    }
                }
                Ok((width, height, pixels))
            }
            other => Err(anyhow!("unsupported SDR capture texture format: {other:?}")),
        }
    })();

    // SAFETY: Matching unmap for successful map on the same subresource.
    unsafe {
        d3d_context.Unmap(&staging_resource, 0);
    }

    let _ = session.Close();
    let _ = frame_pool.Close();

    decode_result
}

#[cfg(target_os = "windows")]
fn create_d3d11_device(
) -> Result<(
    windows::Win32::Graphics::Direct3D11::ID3D11Device,
    windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
)> {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
    };

    let mut device = None;
    let mut context = None;

    // SAFETY: Standard D3D11 device creation with no custom pointers.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .context("failed to create D3D11 device")?;

    let device = device.context("D3D11CreateDevice returned null device")?;
    let context = context.context("D3D11CreateDevice returned null context")?;

    Ok((device, context))
}

#[cfg(target_os = "windows")]
fn create_winrt_d3d_device(
    d3d_device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
) -> Result<windows::Graphics::DirectX::Direct3D11::IDirect3DDevice> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;

    let dxgi = d3d_device
        .cast::<IDXGIDevice>()
        .context("failed to cast D3D11 device to IDXGIDevice")?;

    let inspectable = {
        // SAFETY: WinRT interop helper with a valid IDXGIDevice.
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
    }
    .context("failed to create WinRT IDirect3DDevice")?;

    inspectable
        .cast::<IDirect3DDevice>()
        .context("failed to cast inspectable to IDirect3DDevice")
}

#[cfg(target_os = "windows")]
fn create_frame_pool_with_fallback(
    device: &windows::Graphics::DirectX::Direct3D11::IDirect3DDevice,
    size: windows::Graphics::SizeInt32,
) -> Result<(
    windows::Graphics::Capture::Direct3D11CaptureFramePool,
    bool,
)> {
    use windows::Graphics::Capture::Direct3D11CaptureFramePool;
    use windows::Graphics::DirectX::DirectXPixelFormat;

    if let Ok(pool) = Direct3D11CaptureFramePool::CreateFreeThreaded(
        device,
        DirectXPixelFormat::R16G16B16A16Float,
        1,
        size,
    ) {
        return Ok((pool, true));
    }

    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )
    .context("failed to create frame pool (both HDR and SDR formats)")?;

    Ok((pool, false))
}

#[cfg(target_os = "windows")]
fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(target_os = "windows")]
fn linear_to_srgb_channel_capture(x: f32) -> f32 {
    let x = x.max(0.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}
