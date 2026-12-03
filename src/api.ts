import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'

export type Kind = 'deadline' | 'meeting' | 'periodic' | 'chore'

export interface Settings {
  quietStart: number | null
  quietEnd: number | null
  workStart: number | null
  workEnd: number | null
  paused: boolean
  autostart: boolean
  scale: number
  reducedMotion: boolean
  sound: boolean
  focus: string
}

export interface Task {
  id: number
  title: string
  notes: string
  kind: Kind
  critical: boolean
  dueAt: number
  escalationLevel: 1 | 2 | 3
}

export interface Snapshot {
  reminders: Task[]
  today: Task[]
  upcoming: Task[]
  recurring: Task[]
  settings: Settings
}

export const defaults: Settings = {
  quietStart: null, quietEnd: null, workStart: null, workEnd: null,
  paused: false, autostart: false, scale: 1, reducedMotion: false, sound: false, focus: '',
}

export function useSnapshot() {
  const [data, setData] = useState<Snapshot>({ reminders: [], today: [], upcoming: [], recurring: [], settings: defaults })
  const [error, setError] = useState('')
  const [loaded, setLoaded] = useState(false)
  useEffect(() => {
    let alive = true
    let seenEvent = false
    const subscriptions = [
      listen<Snapshot>('pet:snapshot', event => {
        if (!alive) return
        seenEvent = true
        setData(event.payload)
        setLoaded(true)
      }),
      listen<string>('pet:error', event => {
        if (alive) setError(event.payload)
      }),
    ]
    void Promise.all(subscriptions).then(() => invoke<Snapshot>('snapshot')).then(snapshot => {
      if (!alive || seenEvent) return
      setData(snapshot)
      setLoaded(true)
    }).catch(error => { if (alive) setError(String(error)) })
    return () => {
      alive = false
      for (const subscription of subscriptions) void subscription.then(unlisten => unlisten()).catch(() => undefined)
    }
  }, [])
  return { data, loaded, error, setError }
}

export const open = (label: 'quickadd' | 'settings') => invoke<void>('open_window', { label })
export const hide = () => invoke<void>('hide_window')

export const categories: Record<Kind, string> = {
  deadline: 'Deadline', meeting: 'Meeting', periodic: 'Periodic', chore: 'Chore',
}
