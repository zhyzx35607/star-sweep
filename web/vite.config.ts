import { defineConfig } from 'vite'
import { resolve } from 'path'

export default defineConfig({
  root: resolve(__dirname),
  publicDir: resolve(__dirname, 'public'),
  build: {
    outDir: resolve(__dirname, '../dist-web'),
    emptyOutDir: true,
    target: 'es2020',
  },
  server: {
    port: 5178,
    open: false,
  },
  resolve: {
    alias: {
      '@game': resolve(__dirname, '../miniprogram/game'),
    },
  },
})
