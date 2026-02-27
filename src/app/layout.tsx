import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "Jinx-Vision",
  description: "HDR-aware color picker overlay",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}