import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig(({ mode }) => ({
  base: './',
  plugins: [
    vue(),
    mode === 'toy' && {
      name: 'bilibili-toy',
      transformIndexHtml() {
        return [{
          tag: 'script',
          attrs: { async: true, id: 'toy-sdk', src: 'https://s1.hdslb.com/bfs/seed/toy/app/sdk/toy-sdk.js' },
          injectTo: 'head-prepend',
        }]
      },
    },
  ],
}))
