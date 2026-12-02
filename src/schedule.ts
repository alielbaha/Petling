export type Schedule = {
  schedule: 'one_off' | 'interval' | 'daily_time'
  minutes?: number
  time?: number
}

export function clockMinutes(text: string): number | undefined {
  const match = text.trim().toLowerCase().match(/^(\d{1,2})(?::(\d{2}))?\s*(am|pm)?$/)
  if (!match) return
  const hour = Number(match[1])
  const minute = Number(match[2] ?? 0)
  const period = match[3]
  if (minute > 59 || (period ? hour < 1 || hour > 12 : hour > 23)) return
  return (period ? hour % 12 + (period === 'pm' ? 12 : 0) : hour) * 60 + minute
}

export function parseSchedule(text: string): Schedule | undefined {
  const value = text.trim().toLowerCase().replace(/\s+/g, ' ')
  const duration = value.match(/^(in|every) (\d+)\s*(m|min|mins|minute|minutes|h|hr|hrs|hour|hours)$/)
  if (duration) {
    const minutes = Number(duration[2]) * (duration[3].startsWith('h') ? 60 : 1)
    if (minutes < 1 || minutes > 525600) return
    return { schedule: duration[1] === 'every' ? 'interval' : 'one_off', minutes }
  }
  const daily = value.match(/^(?:daily(?: at)?|every day(?: at)?) (.+)$/)
  const time = clockMinutes(daily?.[1] ?? value.replace(/^at /, ''))
  if (time !== undefined) return { schedule: daily ? 'daily_time' : 'one_off', time }
}

export function timeInput(value: number | null): string {
  if (value === null) return ''
  const hours = String(Math.floor(value / 60)).padStart(2, '0')
  return hours + ':' + String(value % 60).padStart(2, '0')
}
