import '@fontsource/ibm-plex-sans/cyrillic-400.css'
import '@fontsource/ibm-plex-sans/cyrillic-600.css'
import '@fontsource/ibm-plex-sans/latin-400.css'
import '@fontsource/ibm-plex-sans/latin-600.css'
import './styles/index.css'
import './zod-config'

import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import { initTheme } from '@/shared/lib'

import { App } from './App'
import { connectApi } from './providers'

initTheme()
connectApi()

const rootElement = document.getElementById('root')
if (!rootElement) {
  throw new Error('Не найден элемент #root')
}

createRoot(rootElement).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
