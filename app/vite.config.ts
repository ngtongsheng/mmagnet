import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // The CSP allows no `data:` URLs, so every asset must stay a file.
  // light-dark() needs Chrome 123; an older target would rewrite it. WebView2 keeps itself newer than that.
  build: {
    assetsInlineLimit: 0,
    cssTarget: "chrome123",
    // The window and the tray's panel.
    rolldownOptions: { input: ["index.html", "tray.html"] },
  },
  // Tauri's devUrl is fixed, so fail instead of moving to another port.
  server: { port: 5283, strictPort: true },
});
