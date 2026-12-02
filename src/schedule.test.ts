import assert from 'node:assert/strict'
import test from 'node:test'
import { clockMinutes, parseSchedule, timeInput } from './schedule'

test('supports one-off clock and relative schedules', () => {
  assert.deepEqual(parseSchedule('9am'), { schedule: 'one_off', time: 540 })
  assert.deepEqual(parseSchedule('at 17:40'), { schedule: 'one_off', time: 1060 })
  assert.deepEqual(parseSchedule('in 20 min'), { schedule: 'one_off', minutes: 20 })
  assert.deepEqual(parseSchedule('in 2 hours'), { schedule: 'one_off', minutes: 120 })
})

test('supports interval and daily schedules', () => {
  assert.deepEqual(parseSchedule('every 45 min'), { schedule: 'interval', minutes: 45 })
  assert.deepEqual(parseSchedule('Daily at 12am'), { schedule: 'daily_time', time: 0 })
  assert.deepEqual(parseSchedule('every day at 12:10 pm'), { schedule: 'daily_time', time: 730 })
})

test('rejects malformed or out of range schedules', () => {
  for (const time of ['13pm', '9:65', '24:00', 'in 0 minutes', 'every hour', 'in 9999999h', 'tomorrow']) {
    assert.equal(parseSchedule(time), undefined)
  }
})

test('round-trips settings controls', () => {
  for (const minute of [0, 9, 60, 721, 1439]) assert.equal(clockMinutes(timeInput(minute)), minute)
  assert.equal(timeInput(null), '')
})
