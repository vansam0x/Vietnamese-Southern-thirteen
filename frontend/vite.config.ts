import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// For `npm run dev`, start the server with BASE_URL=http://localhost:5173.
const server = "http://localhost:3000";
export default defineConfig({
  plugins: [react()],
  server: {
    proxy: { "/api": server, "/auth": server, "/ws": { target: server, ws: true } },
  },
});
