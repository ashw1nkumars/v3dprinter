import { defineConfig } from 'vitest/config';

export default defineConfig({
  server: { port: 5181, strictPort: true },
  preview: { port: 5181, strictPort: true },
  worker: { format: 'es' },
  build: { target: 'es2022', chunkSizeWarningLimit: 900 },
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
});
