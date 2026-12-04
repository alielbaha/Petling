import { invoke } from '@tauri-apps/api/core'
import { playChime } from './chime'
import { listen } from '@tauri-apps/api/event'
import { useEffect, useRef, useState } from 'react'
import type { FormEvent, ReactNode } from 'react'
import { categories, hide, useSnapshot } from './api'
import type { Kind, Settings, Snapshot, Task } from './api'
import { clockMinutes, parseSchedule, timeInput } from './schedule'

function Panel({ variant, title, children }: { variant: string; title: string; children: ReactNode }) {
  useEffect(() => {
    const close = (event: KeyboardEvent) => {
      if (event.key === 'Escape') void hide()
    }
    window.addEventListener('keydown', close)
    return () => window.removeEventListener('keydown', close)
  }, [])
  return <main className={'window-panel ' + variant}>
    <header className="panel-header">
      <div className="panel-mark" aria-hidden="true"><i /><i /></div>
      <h1>{title}</h1>
    </header>
    {children}
  </main>
}

export function QuickAdd() {
  const first = useRef<HTMLInputElement>(null)
  const [title, setTitle] = useState('')
  const [when, setWhen] = useState('')
  const [kind, setKind] = useState<Kind | ''>('')
  const [notes, setNotes] = useState('')
  const [critical, setCritical] = useState(false)
  const [weekdays, setWeekdays] = useState(0)
  const [start, setStart] = useState('')
  const [end, setEnd] = useState('')
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const schedule = parseSchedule(when)
  const category = kind || (schedule?.schedule === 'interval' ? 'periodic' : 'chore')

  useEffect(() => {
    first.current?.focus()
    const subscription = listen('quickadd:focus', () => first.current?.focus())
    return () => { void subscription.then(stop => stop()) }
  }, [])

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (saving) return
    if (!schedule) {
      setError('Try “9am”, “in 20 min”, “every 45 min” or “daily at 9am”.')
      return
    }
    setSaving(true)
    setError('')
    try {
      await invoke('create_task', { payload: {
        title, notes, kind: category, critical: category === 'deadline' && critical,
        weekdays: schedule.schedule === 'daily_time' ? weekdays : 0,
        windowStart: schedule.schedule !== 'one_off' ? clockMinutes(start) : undefined,
        windowEnd: schedule.schedule !== 'one_off' ? clockMinutes(end) : undefined,
        ...schedule,
      } })
      await hide()
    } catch (error) {
      setError(String(error))
    } finally {
      setSaving(false)
    }
  }

  return <Panel variant="quick-panel" title="Quick add">
    <form className="form" onSubmit={event => void submit(event)}>
      <label>Reminder<input ref={first} value={title} onChange={event => setTitle(event.target.value)} placeholder="What should Petling remember?" required maxLength={180} /></label>
      <label>When<input value={when} onChange={event => setWhen(event.target.value)} placeholder="in 20 min" required maxLength={60} /></label>
      <div className="examples" aria-label="Schedule examples">
        {['9am', 'in 20 min', 'every 45 min', 'daily at 9am'].map(example => <button key={example} type="button" onClick={() => setWhen(example)}>{example}</button>)}
      </div>
      <details className="details">
        <summary>More options</summary>
        <label>Category<select value={category} onChange={event => setKind(event.target.value as Kind)}>{Object.entries(categories).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>
        {category === 'deadline' && <Toggle label="Critical deadline" checked={critical} onChange={setCritical} hint="May alert during quiet hours." />}
        <label>Notes<textarea value={notes} onChange={event => setNotes(event.target.value)} maxLength={2000} rows={2} /></label>
        {schedule?.schedule === 'daily_time' && <fieldset><legend>Repeat on</legend><div className="weekdays">
          {['Mon','Tue','Wed','Thu','Fri','Sat','Sun'].map((day, i) => <button key={day} type="button" aria-pressed={(weekdays & (1 << i)) !== 0} onClick={() => setWeekdays(weekdays ^ (1 << i))}>{day}</button>)}
        </div><span className="hint">Leave blank for every day.</span></fieldset>}
        {schedule && schedule.schedule !== 'one_off' && <TimeRange legend="Delivery window" start={start} end={end} setStart={setStart} setEnd={setEnd} />}
      </details>
      {error && <p className="form-error" role="alert">{error}</p>}
      <footer className="form-footer"><button type="button" onClick={() => void hide()}>Cancel</button><button type="submit" className="primary" disabled={saving}>{saving ? 'Saving…' : 'Add reminder'}</button></footer>
    </form>
  </Panel>
}

function Toggle({ label, checked, onChange, hint }: { label: string; checked: boolean; onChange: (value: boolean) => void; hint?: string }) {
  return <label className="toggle">
    <span>{label}{hint && <small>{hint}</small>}</span>
    <input type="checkbox" checked={checked} onChange={event => onChange(event.target.checked)} />
  </label>
}

function TimeRange({ legend, start, end, setStart, setEnd, hint }: {
  legend: string; start: string; end: string
  setStart: (value: string) => void; setEnd: (value: string) => void; hint?: string
}) {
  return <fieldset className="time-range">
    <legend>{legend}</legend>
    {hint && <span className="hint">{hint}</span>}
    <div><label>From<input type="time" value={start} onChange={event => setStart(event.target.value)} required={end !== ''} /></label>
      <label>To<input type="time" value={end} onChange={event => setEnd(event.target.value)} required={start !== ''} /></label>
      {(start || end) && <button type="button" aria-label={'Clear ' + legend.toLowerCase()} onClick={() => { setStart(''); setEnd('') }}>Clear</button>}</div>
  </fieldset>
}

export function Preferences() {
  const { data, loaded, error } = useSnapshot()
  const repeatingIds = new Set(data.recurring.map(task => task.id))
  const oneTime = [...data.today, ...data.upcoming].filter(task => !repeatingIds.has(task.id))
  return <Panel variant="preferences" title="Preferences">
    {loaded ? <>
      <PreferencesForm initial={data.settings} />
      <ReminderManager tasks={oneTime} />
      <ReminderManager tasks={data.recurring} repeating />
    </> : <p className="hint">{error || 'Loading preferences…'}</p>}
  </Panel>
}

function ReminderManager({ tasks, repeating = false }: { tasks: Task[]; repeating?: boolean }) {
  const headingId = repeating ? 'recurring-heading' : 'one-time-heading'
  const [confirmId, setConfirmId] = useState<number | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  async function remove(id: number) {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      await invoke(repeating ? 'stop_recurring' : 'delete_one_off', { id })
      setConfirmId(null)
    } catch (error) {
      setError(String(error))
    } finally {
      setBusy(false)
    }
  }

  return <section className="preference-group recurring-manager" aria-labelledby={headingId}>
    <h2 id={headingId}>{repeating ? 'Recurring reminders' : 'One-time reminders'}</h2>
    {!tasks.length && <p className="hint">{repeating ? 'No active repeating reminders.' : 'No active one-time reminders.'}</p>}
    {tasks.map(task => <div className="repeat-row" key={task.id}>
      <div className="repeat-details">
        <strong>{task.title}</strong>
        <small className="hint">{repeating ? 'Next scheduled repeat' : 'Due'} · {new Date(task.dueAt * 1000).toLocaleString()}</small>
      </div>
      {confirmId === task.id ? <div className="repeat-actions">
        <button type="button" className="stop-repeat" disabled={busy} onClick={() => void remove(task.id)}>{repeating ? 'Confirm stop' : 'Confirm delete'}</button>
        <button type="button" disabled={busy} onClick={() => setConfirmId(null)}>Cancel</button>
      </div> : <button type="button" className="stop-repeat" disabled={busy}
        aria-label={repeating ? `Stop repeating: ${task.title}` : `Delete reminder: ${task.title}`}
        onClick={() => {
          setConfirmId(task.id)
          setError('')
        }}>{repeating ? 'Stop repeating' : 'Delete'}</button>}
    </div>)}
    {error && <p className="form-error" role="alert">{error}</p>}
  </section>
}

function PreferencesForm({ initial }: { initial: Settings }) {
  const [patch, setPatch] = useState<Partial<Settings>>({})
  const [message, setMessage] = useState('')
  const [error, setError] = useState(false)
  const [saving, setSaving] = useState(false)
  const settings = { ...initial, ...patch }
  const change = <K extends keyof Settings,>(key: K, value: Settings[K]) => {
    setPatch(old => ({ ...old, [key]: value }))
    setMessage('')
  }
  async function save(event: FormEvent) {
    event.preventDefault()
    setSaving(true)
    setMessage('')
    try {
      await invoke<Snapshot>('save_settings', { values: patch })
      setPatch({})
      setError(false)
      setMessage('Preferences saved.')
    } catch (error) {
      setError(true)
      setMessage(String(error))
    } finally {
      setSaving(false)
    }
  }

  async function testSound() {
    setMessage('')
    try {
      if (navigator.userAgent.includes('Windows')) {
        await invoke('preview_chime')
      } else {
        await playChime()
      }
    } catch (error) {
      setError(true)
      setMessage(String(error))
    }
  }

  async function update() {
    setSaving(true)
    setMessage('')
    try {
      setMessage(await invoke<string>('check_update'))
      setError(false)
    } catch (error) {
      setError(true)
      setMessage(String(error))
    } finally {
      setSaving(false)
    }
  }

  return <form className="form" onSubmit={event => void save(event)}>
    <div className="preference-group">
      <TimeRange legend="Quiet hours" hint="Only critical deadlines can alert during this time."
        start={timeInput(settings.quietStart)} end={timeInput(settings.quietEnd)}
        setStart={value => change('quietStart', clockMinutes(value) ?? null)}
        setEnd={value => change('quietEnd', clockMinutes(value) ?? null)} />
      <TimeRange legend="Work hours" hint="Periodic reminders wait until these hours."
        start={timeInput(settings.workStart)} end={timeInput(settings.workEnd)}
        setStart={value => change('workStart', clockMinutes(value) ?? null)}
        setEnd={value => change('workEnd', clockMinutes(value) ?? null)} />
      <Toggle label="Pause reminders" checked={settings.paused} onChange={value => change('paused', value)} />
    </div>
    <div className="preference-group">
      <label>Current focus<input value={settings.focus} maxLength={180} onChange={event => change('focus', event.target.value)} placeholder="Pin a note above Petling" /></label>
      <label className="range">Pet size <output>{Math.round(settings.scale * 100)}%</output>
        <input type="range" min=".7" max="1.25" step=".05" value={settings.scale} onChange={event => change('scale', Number(event.target.value))} />
      </label>
      <Toggle label="Reduced motion" checked={settings.reducedMotion} onChange={value => change('reducedMotion', value)} />
      <Toggle label="Reminder chime" checked={settings.sound} onChange={value => change('sound', value)} />
      <button type="button" onClick={() => void testSound()}>Test sound</button>
      <Toggle label="Launch on login" checked={settings.autostart} onChange={value => change('autostart', value)} />
    </div>
    {message && <p className={error ? 'form-error' : 'confirmation'} role={error ? 'alert' : 'status'}>{message}</p>}
    <footer className="form-footer"><button type="button" onClick={() => void update()} disabled={saving}>Check for updates</button><button type="submit" className="primary" disabled={saving || !Object.keys(patch).length}>Save preferences</button></footer>
  </form>
}
