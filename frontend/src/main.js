import { createApp } from 'vue'
import App from './App.vue'
import './style.css'

// Some controls match :focus-visible even when reached with a pointer.
document.addEventListener('pointerdown', () => {
  document.documentElement.setAttribute('data-pointer-focus', '')
}, { capture: true, passive: true })
document.addEventListener('keydown', (event) => {
  if (event.key === 'Tab') document.documentElement.removeAttribute('data-pointer-focus')
}, { capture: true })

createApp(App).mount('#app')
