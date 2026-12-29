import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "ORBITAL — Space Situational Awareness",
  description: "Propagated orbital states and trajectories from real GP element data",
};

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <head>
        {/* Cesium widget CSS is served alongside CESIUM_BASE_URL from public/cesium. */}
        {/* eslint-disable-next-line @next/next/no-css-tags */}
        <link rel="stylesheet" href="/cesium/Widgets/widgets.css" />
      </head>
      <body className="bg-background text-foreground antialiased">{children}</body>
    </html>
  );
}
