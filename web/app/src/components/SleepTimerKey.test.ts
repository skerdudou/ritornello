import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'
import SleepTimerKey from './SleepTimerKey.vue'
import { customMinutes, deviceNowMs, formatRemaining, remainingSeconds } from './sleepTimer'
import { resetCatalog, useCatalog } from '../composables/useCatalog'
import type { PlayerPayload, SleepMode, SleepTimerState } from '../types'

// The catalog is never loaded here: `t` answers with the key itself, which is
// what the assertions on texts read.

/** A whole second, so the countdown's rounding is not what the test measures. */
const NOW_S = 1_800_000_000

function payload(over: Partial<PlayerPayload> = {}): PlayerPayload {
  return {
    source: 'radio',
    volume: 60,
    muted: false,
    standby: false,
    preset: null,
    preset_count: null,
    preset_name: null,
    status: null,
    overlay: null,
    artist: null,
    title: null,
    album: null,
    duration_s: null,
    origin: null,
    cover_href: null,
    cover_origin: null,
    position_s: null,
    seekable: false,
    can_eject: false,
    has_finite_list: false,
    random: false,
    ...over,
  }
}

function timer(over: Partial<SleepTimerState> = {}): SleepTimerState {
  return { ends_at_unix_s: NOW_S + 1800, mode: 'fade', phase: 'armed', ...over }
}

let wrapper: VueWrapper | null = null

afterEach(() => {
  wrapper?.unmount()
  wrapper = null
  document.body.innerHTML = ''
  resetCatalog()
  vi.useRealTimers()
})

function mountKey(state: PlayerPayload | null, mode: SleepMode = 'fade') {
  wrapper = mount(SleepTimerKey, { props: { state, mode }, attachTo: document.body })
  return wrapper
}

const key = (w: VueWrapper) => w.get('[data-sleep-timer-key]')
const menu = () => document.body.querySelector('[data-sleep-timer-menu]')
const inMenu = (selector: string) => document.body.querySelector<HTMLElement>(`[data-sleep-timer-menu] ${selector}`)

async function openMenu(w: VueWrapper) {
  await key(w).trigger('click')
  await flushPromises()
  expect(menu()).not.toBeNull()
}

async function click(selector: string) {
  const el = inMenu(selector)
  expect(el, selector).not.toBeNull()
  el!.click()
  await flushPromises()
}

describe('SleepTimerKey', () => {
  it('is disabled in standby, where the core ignores SetSleepTimer', () => {
    expect(key(mountKey(payload({ standby: true }))).attributes('disabled')).toBeDefined()
  })

  it('is usable outside standby, and before the first frame', () => {
    // A state not yet received greys nothing, like every other key.
    expect(key(mountKey(payload())).attributes('disabled')).toBeUndefined()
    wrapper!.unmount()
    expect(key(mountKey(null)).attributes('disabled')).toBeUndefined()
  })

  it('starts a timer with the remembered mode and the chosen duration', async () => {
    const w = mountKey(payload(), 'immediate')
    await openMenu(w)
    await click('[data-sleep-minutes="45"]')
    await click('[data-sleep-custom-start]')
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 45, mode: 'immediate' } }]])
    // The menu closes on its own: the choice is made.
    expect(menu()).toBeNull()
  })

  it("the field's hint states the core's bounds, 0 included", async () => {
    // The hint was a fixed "1–600" left behind when 0 became a duration: it
    // now names the very constants the field is validated against.
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({ ok: true, json: async () => ({ sleep_timer_custom_placeholder: '{min}–{max}' }) }),
    )
    await useCatalog().reload()
    const w = mountKey(payload())
    await openMenu(w)
    expect(inMenu('[data-sleep-custom-minutes]')!.getAttribute('placeholder')).toBe('0–600')
    vi.unstubAllGlobals()
  })

  it('fills the field with a duration key, without starting anything', async () => {
    const w = mountKey(payload(), 'fade')
    await openMenu(w)
    await click('[data-sleep-minutes="15"]')
    expect(w.emitted('command')).toBeUndefined()
    expect(menu()).not.toBeNull()
    expect((inMenu('[data-sleep-custom-minutes]') as HTMLInputElement).value).toBe('15')
    // The key that matches the field reads as pressed, and only that one.
    expect(inMenu('[data-sleep-minutes="15"]')!.getAttribute('aria-pressed')).toBe('true')
    expect(inMenu('[data-sleep-minutes="30"]')!.getAttribute('aria-pressed')).toBe('false')
    // A filled duration is corrected by hand, then started.
    await typeMinutes('20')
    expect(inMenu('[data-sleep-minutes="15"]')!.getAttribute('aria-pressed')).toBe('false')
    await click('[data-sleep-custom-start]')
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 20, mode: 'fade' } }]])
  })

  it('opens on an empty field, whatever was filled before', async () => {
    const w = mountKey(payload())
    await openMenu(w)
    await click('[data-sleep-minutes="60"]')
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await flushPromises()
    expect(menu()).toBeNull()
    await openMenu(w)
    expect((inMenu('[data-sleep-custom-minutes]') as HTMLInputElement).value).toBe('')
    expect(inMenu('[data-sleep-custom-start]')!.hasAttribute('disabled')).toBe(true)
  })

  it('starts a timer with the mode picked in the menu', async () => {
    const w = mountKey(payload(), 'fade')
    await openMenu(w)
    expect(inMenu('[data-sleep-mode="fade"]')!.getAttribute('aria-checked')).toBe('true')
    await click('[data-sleep-mode="end_of_track"]')
    expect(inMenu('[data-sleep-mode="end_of_track"]')!.getAttribute('aria-checked')).toBe('true')
    expect(inMenu('[data-sleep-mode="fade"]')!.getAttribute('aria-checked')).toBe('false')
    await click('[data-sleep-minutes="30"]')
    await click('[data-sleep-custom-start]')
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 30, mode: 'end_of_track' } }]])
  })

  it('opens on the remembered mode once the settings arrive after mount', async () => {
    // HomeView mounts with a default and reads `/api/settings` afterwards.
    const w = mountKey(payload(), 'fade')
    await w.setProps({ mode: 'end_of_track' })
    await openMenu(w)
    await click('[data-sleep-minutes="15"]')
    await click('[data-sleep-custom-start]')
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 15, mode: 'end_of_track' } }]])
  })

  it('offers the five durations', async () => {
    const w = mountKey(payload())
    await openMenu(w)
    const minutes = [...document.body.querySelectorAll('[data-sleep-timer-menu] [data-sleep-minutes]')]
      .map((el) => el.getAttribute('data-sleep-minutes'))
    expect(minutes).toEqual(['5', '15', '30', '45', '60'])
    expect(minutes).not.toContain('90')
  })

  it('starts a zero-minute timer typed in the field', async () => {
    const w = mountKey(payload(), 'end_of_track')
    await openMenu(w)
    await typeMinutes('0')
    expect(inMenu('[data-sleep-custom-start]')!.hasAttribute('disabled')).toBe(false)
    await click('[data-sleep-custom-start]')
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 0, mode: 'end_of_track' } }]])
  })

  /** Types `value` into the free-duration field, as a person would. */
  async function typeMinutes(value: string) {
    const field = inMenu('[data-sleep-custom-minutes]') as HTMLInputElement | null
    expect(field).not.toBeNull()
    field!.value = value
    field!.dispatchEvent(new Event('input'))
    await flushPromises()
  }

  it('starts a timer of a typed duration, in the chosen mode', async () => {
    const w = mountKey(payload(), 'fade')
    await openMenu(w)
    await click('[data-sleep-mode="end_of_track"]')
    await typeMinutes('25')
    await click('[data-sleep-custom-start]')
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 25, mode: 'end_of_track' } }]])
    expect(menu()).toBeNull()
  })

  it('starts a typed duration with Enter, as a form does', async () => {
    const w = mountKey(payload(), 'immediate')
    await openMenu(w)
    await typeMinutes('600')
    inMenu('[data-sleep-custom]')!.dispatchEvent(new Event('submit', { cancelable: true }))
    await flushPromises()
    expect(w.emitted('command')).toEqual([[{ cmd: 'SetSleepTimer', arg: { minutes: 600, mode: 'immediate' } }]])
  })

  it('refuses a typed duration the core would ignore: empty, over 600, not whole', async () => {
    const w = mountKey(payload())
    await openMenu(w)
    for (const value of ['', '601', '2.5', '-5']) {
      await typeMinutes(value)
      expect(inMenu('[data-sleep-custom-start]')!.hasAttribute('disabled'), value).toBe(true)
      expect(inMenu('[data-sleep-custom-minutes]')!.getAttribute('aria-invalid'), value).toBe(value === '' ? null : 'true')
      inMenu('[data-sleep-custom]')!.dispatchEvent(new Event('submit', { cancelable: true }))
      await flushPromises()
    }
    expect(w.emitted('command')).toBeUndefined()
    // Both bounds themselves are accepted.
    for (const value of ['0', '600']) {
      await typeMinutes(value)
      expect(inMenu('[data-sleep-custom-start]')!.hasAttribute('disabled'), value).toBe(false)
    }
  })

  it('counts down by itself: 29:59 one second after a 30-minute deadline', async () => {
    vi.useFakeTimers()
    vi.setSystemTime(NOW_S * 1000)
    const w = mountKey(payload({ sleep_timer: timer() }))
    expect(key(w).text()).toContain('30:00')
    await vi.advanceTimersByTimeAsync(1000)
    expect(key(w).text()).toContain('29:59')
    expect(key(w).attributes('aria-label')).toContain('29:59')
  })

  it("the countdown follows the device clock, not the browser's", () => {
    // The Pi has no RTC: its clock was 23 s ahead of the browser's here. The
    // deadline is a device instant, so it is read against the device's clock.
    vi.useFakeTimers()
    vi.setSystemTime(NOW_S * 1000)
    const browserNow = Date.now()
    const deviceNow = browserNow + 23_000
    const w = mountKey(payload({
      device_unix_ms: deviceNow,
      received_at_ms: browserNow,
      sleep_timer: timer({ ends_at_unix_s: deviceNow / 1000 + 120 }),
    }))
    expect(key(w).text()).toContain('02:00')
  })

  it('shows only the icon while no timer runs', () => {
    const w = mountKey(payload())
    expect(key(w).text()).toBe('')
    expect(key(w).attributes('aria-label')).toBe('sleep_timer')
  })

  it('offers +15 min and Cancel only while a timer runs', async () => {
    const idle = mountKey(payload())
    await openMenu(idle)
    expect(inMenu('[data-sleep-extend]')).toBeNull()
    expect(inMenu('[data-sleep-cancel]')).toBeNull()
    idle.unmount()
    document.body.innerHTML = ''

    const running = mountKey(payload({ sleep_timer: timer() }))
    await openMenu(running)
    await click('[data-sleep-extend]')
    expect(running.emitted('command')).toEqual([[{ cmd: 'ExtendSleepTimer', arg: 15 }]])

    await openMenu(running)
    await click('[data-sleep-cancel]')
    expect(running.emitted('command')![1]).toEqual([{ cmd: 'CancelSleepTimer' }])
  })

  it('reads the fade label while fading, not a countdown', () => {
    vi.useFakeTimers()
    vi.setSystemTime(NOW_S * 1000)
    const w = mountKey(payload({ sleep_timer: timer({ ends_at_unix_s: NOW_S + 8, phase: 'fading' }) }))
    expect(key(w).text()).toContain('sleep_timer_fading')
    expect(key(w).text()).not.toContain('00:08')
  })

  it('reads the end-of-track label while waiting for the track to end', () => {
    vi.useFakeTimers()
    vi.setSystemTime(NOW_S * 1000)
    // `ends_at` is then the 5-minute cap, not a deadline worth counting down.
    const w = mountKey(payload({ sleep_timer: timer({ ends_at_unix_s: NOW_S + 300, phase: 'waiting_end_of_track' }) }))
    expect(key(w).text()).toContain('sleep_timer_waiting')
    expect(key(w).text()).not.toContain('05:00')
  })
})

describe('deviceNowMs', () => {
  it('is the device clock at receipt plus the time elapsed since', () => {
    const s = payload({ device_unix_ms: 1_000_000, received_at_ms: 500 })
    expect(deviceNowMs(s, 500)).toBe(1_000_000)
    expect(deviceNowMs(s, 3_500)).toBe(1_003_000)
  })

  it("falls back to the browser's clock when either stamp is absent", () => {
    expect(deviceNowMs(null, 42)).toBe(42)
    expect(deviceNowMs(payload(), 42)).toBe(42)
    expect(deviceNowMs(payload({ device_unix_ms: 1_000_000 }), 42)).toBe(42)
    expect(deviceNowMs(payload({ received_at_ms: 5 }), 42)).toBe(42)
  })
})

describe('sleep timer arithmetic', () => {
  it('never goes below zero, and rounds up', () => {
    expect(remainingSeconds(NOW_S, NOW_S * 1000 + 5000)).toBe(0)
    expect(remainingSeconds(NOW_S + 10, NOW_S * 1000 + 500)).toBe(10)
  })

  it('writes mm:ss under an hour and h:mm:ss from an hour', () => {
    expect(formatRemaining(1799)).toBe('29:59')
    expect(formatRemaining(59)).toBe('00:59')
    expect(formatRemaining(3599)).toBe('59:59')
    expect(formatRemaining(3600)).toBe('1:00:00')
    expect(formatRemaining(5400 + 61)).toBe('1:31:01')
  })

  it('reads a typed duration only as a whole number of minutes from 0 to 600', () => {
    // The field binds a string once edited, a number before.
    expect(customMinutes('25')).toBe(25)
    expect(customMinutes(' 25 ')).toBe(25)
    expect(customMinutes(1)).toBe(1)
    expect(customMinutes('0')).toBe(0)
    expect(customMinutes(0)).toBe(0)
    expect(customMinutes('600')).toBe(600)
    for (const bad of ['', '  ', '601', '2.5', '-5', 'abc', '1e2x']) {
      expect(customMinutes(bad), bad).toBeNull()
    }
  })
})
