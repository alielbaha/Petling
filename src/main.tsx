import { createRoot } from 'react-dom/client'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { QuickAdd, Preferences } from './Panels'
import { Pet } from './Pet'
import './style.css'

const label = getCurrentWindow().label
document.documentElement.dataset.window = label
createRoot(document.getElementById('root')!).render(
  label === 'quickadd' ? <QuickAdd /> : label === 'settings' ? <Preferences /> : <Pet />,
)
