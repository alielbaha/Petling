import { invoke } from '@tauri-apps/api/core'
import { playChime } from './chime'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { PointerEvent } from 'react'
import { categories, open, useSnapshot } from './api'
import type { Task } from './api'
import { Character, Confetti } from './Character'
import type { Pose } from './Character'

const dueTime = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' })
const dueDate = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })

export function Pet() {
  const { data, loaded, error, setError } = useSnapshot()
  const [view, setView] = useState<'today' | 'reminder' | null>(null)
  const [hover, setHover] = useState(false)
  const [dragging, setDragging] = useState(false)
  const [celebrating, setCelebrating] = useState(false)
  const [busy, setBusy] = useState(false)
  const [index, setIndex] = useState(0)
  const [snoozeOpen, setSnoozeOpen] = useState(false)
  const [stopId, setStopId] = useState<number | null>(null)
  const surface = useRef<HTMLElement>(null)
  const drag = useRef<{ x: number; y: number; moved: boolean; start: Promise<boolean>; move?: Promise<void> } | null>(null)
  const timer = useRef<number>(0)
  const current = data.reminders[index] ?? data.reminders[0]
  const level = current?.escalationLevel ?? 0
  const listedTasks = [...data.today, ...data.upcoming]
  const pose: Pose = dragging ? 'dragging' : celebrating ? 'celebrate' : level === 2 ? 'insist' :
    level === 1 ? 'nudge' : data.settings.paused ? 'sleepy' : hover ? 'attentive' : 'idle'
  const panel = error ? 'error' : view === 'today' ? 'today' :
    current && (level < 3 || view === 'reminder') ? 'reminder' : null
  const scale = data.settings.scale * (level === 2 && !data.settings.reducedMotion ? 1.4 : 1)

  const detectHits = useCallback(() => {
    const regions = Array.from(surface.current?.querySelectorAll<HTMLElement>('[data-hit]') ?? []).map(element => {
      const box = element.getBoundingClientRect()
      return { x: box.x, y: box.y, width: box.width, height: box.height, ellipse: element.dataset.hit === 'ellipse' }
    })
    void invoke('hit_regions', { regions }).catch(console.error)
  }, [])

  useLayoutEffect(() => {
    detectHits()
    const controls = new ResizeObserver(detectHits)
    surface.current?.querySelectorAll('[data-hit]').forEach(element => controls.observe(element))
    return () => controls.disconnect()
  }, [detectHits, loaded, panel, scale, data.reminders.length, level, Boolean(data.settings.focus)])

  useEffect(() => {
    const celebration = listen<{ state: string }>('pet:state', event => {
      if (event.payload.state !== 'celebrate') return
      setCelebrating(true)
      clearTimeout(timer.current)
      timer.current = window.setTimeout(() => setCelebrating(false), 1100)
    })
    const due = listen('reminder:due', () => {
      setIndex(0)
      setView(null)
    })
    const chime = listen('pet:chime', () => { void playChime().catch(console.error) })
    return () => {
      clearTimeout(timer.current)
      void celebration.then(stop => stop())
      void due.then(stop => stop())
      void chime.then(stop => stop())
    }
  }, [])

  useEffect(() => {
    setSnoozeOpen(false)
    setStopId(null)
  }, [current?.id, panel])
  useEffect(() => { if (level === 3) setView(null) }, [level])

  async function action(task: Task, command: 'complete' | 'snooze' | 'dismiss' | 'stop_recurring', minutes?: number) {
    if (busy) return
    setBusy(true)
    try {
      await invoke(command, { id: task.id, minutes })
      setIndex(0)
      setView(null)
      setSnoozeOpen(false)
    } catch (error) {
      setError(String(error))
    } finally {
      setBusy(false)
    }
  }

  function down(event: PointerEvent<HTMLButtonElement>) {
    if (event.button !== 0) return
    event.currentTarget.setPointerCapture(event.pointerId)
    drag.current = { x: event.screenX, y: event.screenY, moved: false, start: Promise.resolve(false) }
  }

  function move(event: PointerEvent<HTMLButtonElement>) {
    const gesture = drag.current
    if (!gesture) return
    if (!gesture.moved && Math.hypot(event.screenX - gesture.x, event.screenY - gesture.y) >= 5) {
      gesture.moved = true
      gesture.start = invoke<boolean>('drag_start', { deltaX: event.screenX - gesture.x, deltaY: event.screenY - gesture.y }).then(active => {
        if (drag.current === gesture) setDragging(active)
        return active
      }).catch(error => { setError(String(error)); return false })
    }
    if (gesture.moved && !gesture.move) {
      gesture.move = gesture.start.then(async active => {
        if (active) await invoke('drag_move')
      }).catch(error => setError(String(error))).finally(() => { gesture.move = undefined })
    }
  }

  function toggle() {
    setView(view === 'today' ? null : current ? 'reminder' : 'today')
  }

  async function end(cancelled = false) {
    const gesture = drag.current
    drag.current = null
    if (!gesture) return
    if (!gesture.moved && !cancelled) toggle()
    if (await gesture.start) {
      try {
        await gesture.move
        await invoke('drag_end')
      } catch (error) {
        setError(String(error))
      } finally {
        setDragging(false)
      }
    }
  }

  const openPanel = (label: 'quickadd' | 'settings') => {
    void open(label).catch(error => setError(String(error)))
  }

  return <main ref={surface} className="pet-stage" data-pose={pose} data-reduced={data.settings.reducedMotion}>
    {panel && <section data-hit="rectangle" className={'bubble ' + (level === 2 ? 'insist-bubble' : '')} aria-label={panel === 'today' ? 'Scheduled reminders' : 'Reminder'}>
      {panel === 'error' ? <>
        <div className="bubble-heading"><span className="tag warning">Petling</span><button className="icon-button" onClick={() => setError('')} aria-label="Close error">×</button></div>
        <p role="alert" className="bubble-error">{error}</p>
      </> : panel === 'reminder' && current ? <>
        <div className="bubble-heading">
          <span className={'tag ' + (current.critical ? 'warning' : '')}><i />{current.critical ? 'Critical deadline' : categories[current.kind]}</span>
          <button className="icon-button" onClick={() => setView('today')} title="Scheduled reminders" aria-label="Scheduled reminders">☰</button>
        </div>
        <h1 title={current.title}>{current.title}</h1>
        {current.notes && <p className="bubble-note" title={current.notes}>{current.notes}</p>}
        {snoozeOpen ? <div className="actions" aria-label="Snooze duration">
          {[5, 15, 60].map(minutes => <button key={minutes} disabled={busy} onClick={() => void action(current, 'snooze', minutes)}>{minutes} min</button>)}
          <button className="icon-button" onClick={() => setSnoozeOpen(false)} aria-label="Cancel snooze">×</button>
        </div> : <div className="actions">
          <button className="primary" disabled={busy} onClick={() => void action(current, 'complete')}>✓ Done</button>
          <button disabled={busy} onClick={() => setSnoozeOpen(true)}>Snooze</button>
          <button disabled={busy} onClick={() => void action(current, 'dismiss')}>Dismiss</button>
        </div>}
        {data.recurring.some(task => task.id === current.id) && <div className="repeat-actions">
          <button className="text-button stop-repeat" disabled={busy} onClick={() => {
            if (stopId === current.id) void action(current, 'stop_recurring')
            else setStopId(current.id)
          }}>{stopId === current.id ? 'Confirm stop repeating' : 'Stop repeating'}</button>
          {stopId === current.id && <button className="text-button" disabled={busy} onClick={() => setStopId(null)}>Cancel</button>}
        </div>}
        {data.reminders.length > 1 && <button className="text-button next" onClick={() => setIndex(((data.reminders.indexOf(current) + 1) % data.reminders.length))}>
          Next reminder · {data.reminders.indexOf(current) + 1}/{data.reminders.length}
        </button>}
        {level === 3 && <button className="text-button next" onClick={() => setView(null)}>Back to badge</button>}
      </> : <>
        <div className="bubble-heading"><span className="tag"><i />{data.upcoming.length ? 'Schedule' : 'Today'}</span><button className="icon-button" aria-label={current ? 'Back to reminder' : 'Close schedule'} onClick={() => setView(current ? 'reminder' : null)}>×</button></div>
        {listedTasks.length ? <ul className="today-list">
          {listedTasks.map((task, index) => <li key={task.id}>
            <span title={task.title}>{task.title}</span>
            <time>{(index < data.today.length ? dueTime : dueDate).format(task.dueAt * 1000)}</time>
          </li>)}
        </ul> : <p className="empty">No scheduled reminders.</p>}
        <div className="actions">
          <button className="primary" onClick={() => openPanel('quickadd')}>＋ Quick add</button>
          <button onClick={() => openPanel('settings')}>Preferences</button>
        </div>
      </>}
    </section>}
    {data.settings.focus && !panel && <button className="focus-pin" data-hit="rectangle" title={data.settings.focus} onClick={() => openPanel('settings')}><i />{data.settings.focus}</button>}
    {loaded && <div className="character-anchor">
      <div className="pet-shadow" />
      <button type="button" className="character" data-hit="ellipse" tabIndex={-1} aria-label="Petling, scheduled reminders"
        style={{ width: 94 * scale, height: 78 * scale }}
        onPointerEnter={() => setHover(true)} onPointerLeave={() => setHover(false)}
        onPointerDown={down} onPointerMove={move}
        onPointerUp={() => void end()} onPointerCancel={() => void end(true)}
        onClick={event => { if (event.detail === 0) toggle() }}>
        <Character pose={pose} />
      </button>
      {data.reminders.length > 0 && (level === 3 || data.reminders.length > 1) &&
        <button className="badge" data-hit="ellipse" aria-label={data.reminders.length + ' pending reminders'}
          onClick={() => { setIndex(0); setView('reminder') }}>{data.reminders.length}</button>}
    </div>}
    {celebrating && !data.settings.reducedMotion && <Confetti />}
  </main>
}
