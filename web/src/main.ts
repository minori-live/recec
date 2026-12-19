import { createApp } from 'vue'
import '@fontsource-variable/space-grotesk'
import '@fontsource/ibm-plex-mono/latin-500.css'
import './style.css'
import App from './App.vue'
import { bindToySafeArea } from './toy'

const host = document.getElementById('app')!
const app = createApp(App)
if (import.meta.env.MODE === 'toy') app.onUnmount(bindToySafeArea(host))
app.mount(host)
