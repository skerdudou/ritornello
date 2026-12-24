import { flushPromises, mount } from '@vue/test-utils'
import { nextTick, reactive } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { resetCatalog, useCatalog } from '../composables/useCatalog'
import type { ComponentOffer, Fit, SettingsPayload, UpdatePayload } from '../types'
import UpdateCard from './UpdateCard.vue'

// The browser's zone and offset are the test machine's own: pinned here so
// the zone warning depends on the fixture only.
const browser = vi.hoisted(() => ({ zone: 'Europe/Paris', offset: 3600 }))
vi.mock('../composables/timezone', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../composables/timezone')>()),
  browserZone: () => browser.zone,
  browserOffsetSeconds: () => browser.offset,
}))

// The catalog keys this card reads are already shipped in `en.toml` (Ruling
// 43), so this fixture is a literal copy of the real English strings rather
// than an invented one — a drift between the two would not be caught by a
// fixture that made something up instead.
const CATALOG = {
  update_title: 'Updates',
  update_no_release: 'No release published yet',
  update_only_prereleases:
    'Only prereleases are published; tick “Offer beta versions” below to be offered them',
  update_never_checked: 'Never checked',
  update_aligned: 'Up to date',
  update_aligned_release: 'Up to date with version {version}',
  update_core_unchanged: '(not changed by {release})',
  system_version: 'Core version',
  update_unknown: 'Unknown',
  update_rolled_back: 'The update did not start and the previous version was put back',
  update_rollback_failed:
    'The update did not start, and putting the previous version back did not fully succeed — see the log',
  update_partial_failure_note:
    'If several components were involved, only the first failure is shown here — see the log for the rest',
  // Read by `UpdateSummary.vue`, mounted inside this card since Task 5: the
  // summary line moved to its own component, but this card's fixture still
  // has to prime it, the same way it primes every other key the card reads
  // through a child.
  update_out_of_step: '{count} components to update to {version}',
  update_out_of_step_one: '{name}: {installed} → {offered}',
  update_detail: 'Detail',
  update_release_notes: 'Release notes',
  update_check: 'Check for updates',
  update_install: 'Install',
  // Task 6: the automatic-checks policy, folded into this card below a
  // separator, and the beta switch that sits above it.
  update_policy_label: 'Automatic checks',
  update_policy_off: 'Off',
  update_policy_check: 'Check only',
  update_policy_check_and_install: 'Check and install',
  update_policy_check_and_install_all: 'Check and install, third-party plugins included',
  update_sources_configure: 'Configure sources',
  update_hour_label: 'Hour',
  update_cadence_label: 'Cadence',
  update_cadence_daily: 'Daily',
  update_cadence_weekly: 'Weekly',
  update_cadence_day_label: 'Day',
  update_prereleases_label: 'Offer beta versions',
  update_prereleases_help:
    'Including when you check by hand; a finished release replaces them as soon as one is published.',
  weekday_sunday: 'Sunday',
  weekday_monday: 'Monday',
  weekday_tuesday: 'Tuesday',
  weekday_wednesday: 'Wednesday',
  weekday_thursday: 'Thursday',
  weekday_friday: 'Friday',
  weekday_saturday: 'Saturday',
  save: 'Save',
  update_major_waiting:
    'A major update is available: it changes how the core and its plugins talk, so it is not installed automatically. Install it from here when you can.',
  update_major_refused: 'Refused by the new core until updated: {components}',
  update_hour_zone_warning:
    'The device is on {device_zone}, your browser on {browser_zone}: {device_time} on the device is {browser_time} for you.',
}

// The card is handed its payload as a prop and never fetches anything itself
// (see UpdateCard.vue), but it still reads the shared catalog through
// `useCatalog` for every label it shows — so that singleton must be primed
// before each mount, the same way `CoverCacheDetails.test.ts` primes it for a
// component one level up.
beforeEach(async () => {
  resetCatalog()
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string) =>
      url === '/api/i18n'
        ? new Response(JSON.stringify(CATALOG), { status: 200 })
        : new Response('', { status: 404 }),
    ),
  )
  await useCatalog().reload()
})

afterEach(() => {
  vi.unstubAllGlobals()
})

// A payload builder, so each test states only what it is about.
function payload(over: Partial<UpdatePayload> = {}): UpdatePayload {
  return {
    outcome: { kind: 'ok' },
    release_version: '0.3.0',
    release_url: 'https://github.com/skerdudou/ritornello/releases/tag/v0.3.0',
    last_check_unix_s: 1_760_000_000,
    components: [
      {
        name: 'core',
        kind: 'core',
        declared: true,
        binary_present: true,
        installed: '0.2.0',
        offered: '0.3.0',
        availability: 'update_available',
      },
    ],
    major_update_waiting: false,
    busy: null,
    last_rollback: null,
    ...over,
  }
}

// A settings builder, mirroring the shape `ConfigView.vue` keeps as its own
// default (the fields this card actually reads and writes; the rest of
// `SettingsPayload` is filled with values this card never touches).
function settings(over: Partial<SettingsPayload> = {}): SettingsPayload {
  return {
    volume_repeat_initial_ms: 800,
    volume_repeat_interval_ms: 200,
    startup_power: 'on',
    date_format: 'day_month_year',
    clock_24h: true,
    overlay_ms: 5000,
    tens_window_ms: 5000,
    seek_step_s: 10,
    cover_cache_budget_mio: 50,
    cover_download_max_mio: 2,
    cover_source_max_mio: 20,
    cover_rendition: true,
    cover_max_edge_px: 640,
    cover_jpeg_quality: 85,
    cover_passthrough_max_ko: 150,
    cover_max_pixels_mpx: 16,
    update_policy: 'off',
    update_hour: 3,
    update_cadence: { kind: 'daily' },
    update_prereleases: false,
    sleep_timer_mode: 'fade',
    lock_sound: 'a', lock_sound_volume: 2,
    alarms: [],
    ...over,
  }
}

// `settings` is reactive because the page's is: the card writes into it in
// place (the update hour's v-model). @vue/test-utils 2.6 stopped making a
// plain object prop deeply reactive, so a plain one here left the typed hour
// unrendered ("follows the hour being typed" failed on the bump).
function mountCard(update: UpdatePayload, over: Partial<SettingsPayload> = {}) {
  return mount(UpdateCard, { props: { update, settings: reactive(settings(over)) } })
}

describe('UpdateCard', () => {
  // Task 5: the line used to name the core alone and say nothing when other
  // components were out of step — the very defect an owner reported after a
  // beta offered ten plugins the card stayed silent about. The line now
  // counts every component out of step and, for exactly one, names it rather
  // than showing a bare pair (a payload with only the core out of step is
  // this single-component case, so it still reads as a name and two
  // numbers, just no longer bare).
  it('says a version is available, naming the one component and both numbers', () => {
    const w = mountCard(payload())
    // The whole rendered sentence, with toBe: asserting `toContain('0.3.0')`
    // would pass just as well if the two numbers were swapped.
    expect(w.get('[data-update-summary]').text()).toBe('core: 0.2.0 → 0.3.0')
  })

  // The installed core's number, not the offered one: in this payload the
  // two differ, so reading `offered` (or the release's version) fails here.
  it('shows the version of the core that runs', () => {
    const w = mountCard(payload())
    expect(w.get('[data-update-core-version]').text()).toBe('Core version : 0.2.0')
  })

  // Before any check the core already sends its own row, so the line does
  // not wait for GitHub; it is absent only while no row has been read.
  it('shows the core version before any check, and nothing before the first read', () => {
    const never = payload({ outcome: { kind: 'never_checked' }, release_version: null })
    never.components[0] = { ...never.components[0]!, offered: null, availability: 'unknown' }
    expect(mountCard(never).get('[data-update-core-version]').text()).toBe('Core version : 0.2.0')
    expect(mountCard(payload({ components: [] })).find('[data-update-core-version]').exists()).toBe(false)
  })

  it('says nothing has been published rather than showing a fault', () => {
    const w = mountCard(payload({ outcome: { kind: 'no_release' }, release_version: null }))
    expect(w.get('[data-update-summary]').text()).toBe('No release published yet')
    expect(w.find('[data-update-error]').exists()).toBe(false)
  })

  // The payload is the shape the core really sends for this outcome: it
  // rebuilds every row against an empty offer, so the core row is `unknown`
  // with no offered version. That is what makes this test discriminating —
  // read as anything but its own sentence, this payload falls through to
  // "Up to date", which is the defect: a beta was published, the switch was
  // off, and the card claimed the device was current.
  it('names the switch when only prereleases are published', () => {
    const w = mountCard(
      payload({
        outcome: { kind: 'only_prereleases' },
        release_version: null,
        components: [
          {
            name: 'core',
            kind: 'core',
            declared: true,
            binary_present: true,
            installed: '0.2.0',
            offered: null,
            availability: 'unknown',
          },
        ],
      }),
    )
    expect(w.get('[data-update-summary]').text()).toBe(
      'Only prereleases are published; tick “Offer beta versions” below to be offered them',
    )
    // A statement, not a fault: nothing failed here.
    expect(w.find('[data-update-error]').exists()).toBe(false)
  })

  it('shows a failed check as an error, with the reason', () => {
    const w = mountCard(payload({ outcome: { kind: 'failed', detail: 'HTTP 403' } }))
    expect(w.get('[data-update-error]').text()).toBe('HTTP 403')
  })

  it('disables both buttons and shows what is happening while busy', () => {
    const w = mountCard(payload({ busy: 'Installing radio…' }))
    expect(w.get('[data-update-busy]').text()).toBe('Installing radio…')
    expect(w.get('[data-update-check]').attributes('disabled')).toBeDefined()
    expect(w.get('[data-update-install]').attributes('disabled')).toBeDefined()
  })

  // Seen on the Pi: 0.3.1-beta.2 shipped one plugin, and the card showed
  // nothing but the core's 0.3.1-beta.1, as if the update had not taken.
  it('names the release, and says the core did not change in it', () => {
    const core = payload().components[0]!
    const at = (installed: string) =>
      mountCard(
        payload({
          release_version: '0.3.1-beta.2',
          components: [{ ...core, installed, offered: installed, availability: 'aligned' }],
        }),
      )
    const behind = at('0.3.1-beta.1')
    expect(behind.get('[data-update-summary]').text()).toBe('Up to date with version 0.3.1-beta.2')
    expect(behind.get('[data-update-core-version]').text().replace(/\s+/g, ' ')).toBe(
      'Core version : 0.3.1-beta.1 (not changed by 0.3.1-beta.2)',
    )
    expect(at('0.3.1-beta.2').get('[data-update-core-version]').text()).toBe('Core version : 0.3.1-beta.2')
  })

  it('offers no install when everything is aligned', () => {
    const w = mountCard(
      payload({
        components: [
          {
            name: 'core',
            kind: 'core',
            declared: true,
            binary_present: true,
            installed: '0.3.0',
            offered: '0.3.0',
            availability: 'aligned',
          },
        ],
      }),
    )
    expect(w.get('[data-update-install]').attributes('disabled')).toBeDefined()
    expect(w.get('[data-update-summary]').text()).toBe('Up to date with version 0.3.0')
  })

  /// Without this the only trace of a 3 a.m. rollback is a version number
  /// that did not move.
  it('reports a rollback that happened while nobody was watching', () => {
    const w = mountCard(
      payload({
        last_rollback: {
          at_unix_s: 1_760_000_500,
          restored: ['core'],
          failed: [],
          core_restored: true,
        },
      }),
    )
    expect(w.get('[data-update-rollback]').text()).toBe(
      'The update did not start and the previous version was put back',
    )
  })

  /// **A rollback that put nothing back must not read like one that
  /// succeeded.** The unit writes an empty `restored` and a populated
  /// `failed` when the backup manifest is corrupt, and then deliberately does
  /// not restart the service — so the device is down, and the sentence the
  /// operator eventually reads used to tell them the previous version was in
  /// place.
  ///
  /// Two rows, because a single one could not tell the two clauses apart: the
  /// first restored nothing at all, the second restored one thing and failed
  /// on another. Both are "not a clean rollback", and each on its own must
  /// take the other sentence.
  it.each([
    ['nothing was restored', [] as string[], ['backup manifest at /var/…: expected value']],
    ['something could not be restored', ['radio'], ['core: Permission denied']],
  ])('does not claim the previous version is back when %s', (_why, restored, failed) => {
    const w = mountCard(
      payload({
        last_rollback: { at_unix_s: 1_760_000_500, restored, failed, core_restored: false },
      }),
    )
    expect(w.get('[data-update-rollback]').text()).toBe(
      'The update did not start, and putting the previous version back did not fully succeed — see the log',
    )
  })

  it('emits check when the button is pressed', async () => {
    const w = mountCard(payload())
    await w.get('[data-update-check]').trigger('click')
    expect(w.emitted('check')).toHaveLength(1)
  })

  it('emits install when the button is pressed and something is actionable', async () => {
    const w = mountCard(payload())
    await w.get('[data-update-install]').trigger('click')
    expect(w.emitted('install')).toHaveLength(1)
  })

  // Ruling 50-2: this payload has one message field for a gesture that can
  // touch five components. The card states that limit plainly rather than
  // pretending the shown cause is the only one, in a line the exact-text
  // assertion on `[data-update-error]` above cannot see and so cannot break.
  it('says plainly that a failure names only the first cause', () => {
    const w = mountCard(payload({ outcome: { kind: 'failed', detail: 'HTTP 403' } }))
    expect(w.get('[data-update-error-note]').text()).toBe(
      'If several components were involved, only the first failure is shown here — see the log for the rest',
    )
  })

  it('has no partial-failure note when there is no failure to caveat', () => {
    const w = mountCard(payload())
    expect(w.find('[data-update-error-note]').exists()).toBe(false)
  })

  it('holds one save path, and the two action buttons are not it', async () => {
    // The separator carries the card's meaning: above it, two buttons that
    // act at once; below it, settings that wait. That is why merging does
    // not break the written decision refusing "two save paths behind one
    // title" — there is only one.
    //
    // m9: the original body only ever clicked Check, so half the claim
    // ("the two action buttons") was unproven — a regression wiring Install
    // to `save` instead of `install` would have passed this test unnoticed.
    // `payload()`'s default component is `update_available`, so Install is
    // not disabled here.
    const w = mount(UpdateCard, { props: { update: payload(), settings: settings() } })
    expect(w.findAll('[data-update-save]')).toHaveLength(1)
    await w.find('[data-update-check]').trigger('click')
    expect(w.emitted('save')).toBeUndefined()
    expect(w.emitted('check')).toHaveLength(1)
    await w.find('[data-update-install]').trigger('click')
    expect(w.emitted('save')).toBeUndefined()
    expect(w.emitted('install')).toHaveLength(1)
    await w.find('[data-update-save]').trigger('click')
    expect(w.emitted('save')).toHaveLength(1)
  })

  it('puts the beta switch and the automatic policy in one card, two lines apart', () => {
    // The argument for "Offer" rather than "Install" is now visible to the
    // eye: installing depends on the policy right below it.
    //
    // m9: existence alone (`.exists()`) does not prove either "two lines
    // apart" or even an order between the two — a policy control rendered
    // above the switch, or anywhere else on the page, would have passed.
    // `compareDocumentPosition` proves the switch's line comes first.
    const w = mount(UpdateCard, { props: { update: payload(), settings: settings() } })
    const prereleases = w.get('[data-update-prereleases]').element
    const policy = w.get('[data-update-policy]').element
    expect(prereleases.compareDocumentPosition(policy) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    // "Two lines apart": the switch's own line and the policy's own line are
    // adjacent siblings under the same section, with nothing else rendered
    // by this card between them.
    const prereleasesLine = prereleases.closest('label')!
    expect(prereleasesLine.nextElementSibling?.contains(policy)).toBe(true)
  })

  it('offers four policies, the fourth under its own label', async () => {
    // The options of a closed Select live in a detached fragment, so the list
    // is opened first. Four values, in this order, each with the text of its
    // own catalog key — a fourth item that reused the third key's label
    // would read as a duplicate and could not be told apart.
    const w = mount(UpdateCard, {
      props: { update: payload(), settings: settings() },
      attachTo: document.body,
    })
    await w.get('[data-update-policy]').trigger('keydown', { key: 'Enter' })
    await nextTick()
    const options = Array.from(document.body.querySelectorAll('[role="option"]'))
    expect(options.map((o) => o.textContent?.trim())).toEqual([
      'Off',
      'Check only',
      'Check and install',
      'Check and install, third-party plugins included',
    ])
    w.unmount()
    document.body.innerHTML = ''
  })

  it('labels the trigger with the fourth policy when it is the stored one', () => {
    const w = mount(UpdateCard, {
      props: { update: payload(), settings: settings({ update_policy: 'check_and_install_all' }) },
    })
    expect(w.get('[data-update-policy]').text()).toBe('Check and install, third-party plugins included')
  })

  it('emits sources when the configure button is pressed, and never saves', async () => {
    const w = mountCard(payload())
    const button = w.get('[data-update-sources]')
    expect(button.text()).toBe('Configure sources')
    await button.trigger('click')
    expect(w.emitted('sources')).toHaveLength(1)
    expect(w.emitted('save')).toBeUndefined()
  })
  describe('a major update waiting', () => {
    const REFUSED: Fit = {
      fit: 'refused',
      refusal: { reason: 'major', gaps: [{ contract: 'source', plugin: { major: 1, minor: 0 }, core: { major: 2, minor: 0 } }] },
    }
    const plugin = (name: string, over: Partial<ComponentOffer>): ComponentOffer => ({
      name,
      kind: 'plugin',
      declared: true,
      binary_present: true,
      installed: '0.2.0',
      offered: '0.3.0',
      availability: 'update_available',
      ...over,
    })
    // The night skipped a break: the core row breaks, `radio` depends on it
    // and goes with it by default (not refused), `files` depends on it but
    // cannot be installed from the device, and a third party's `zed` is not
    // updated by the release and its live announcement is refused by the
    // offered core.
    const rows = (): ComponentOffer[] => [
      {
        name: 'core', kind: 'core', declared: true, binary_present: true,
        installed: '0.2.0', offered: '0.3.0', availability: 'update_available', breaking: true,
      },
      plugin('radio', { with_core: { fit: 'compatible' }, with_running_core: REFUSED }),
      plugin('files', { installable: false, needs_companion: 'files-mount', with_core: { fit: 'compatible' }, with_running_core: REFUSED }),
      plugin('zed', { kind: 'third_party', third_party_repo: 'someone/zed', offered: null, availability: 'unknown', with_core: REFUSED, installed_with_core: REFUSED }),
      // A third party with an update the running core accepts, never ticked
      // by default, whose running binary the new core refuses.
      plugin('yak', {
        kind: 'third_party', third_party_repo: 'someone/yak',
        with_core: REFUSED, with_running_core: { fit: 'compatible' }, installed_with_core: REFUSED,
      }),
      // An unticked-by-default third party whose update depends on the new
      // core but whose running binary it accepts: not refused.
      plugin('gnu', {
        kind: 'third_party', third_party_repo: 'someone/gnu',
        with_core: { fit: 'compatible' }, with_running_core: REFUSED, installed_with_core: { fit: 'compatible' },
      }),
    ]

    it('says it waits for a gesture and names what the new core would refuse', () => {
      const w = mountCard(payload({ components: rows(), major_update_waiting: true }))
      expect(w.get('[data-update-major-waiting]').text()).toBe(CATALOG.update_major_waiting)
      expect(w.get('[data-update-major-waiting-refused]').text()).toBe(
        'Refused by the new core until updated: files, zed, yak',
      )
    })

    it('says nothing when no major update waits', () => {
      const w = mountCard(payload({ components: rows(), major_update_waiting: false }))
      expect(w.find('[data-update-major-waiting]').exists()).toBe(false)
      expect(w.find('[data-update-major-waiting-refused]').exists()).toBe(false)
    })
  })

  describe('the update hour across time zones', () => {
    /** Serves the catalog, and `/api/system` with `system` — or fails it
     *  when `system` is `null`. */
    function serve(system: Record<string, unknown> | null) {
      vi.stubGlobal(
        'fetch',
        vi.fn(async (url: string) => {
          if (url === '/api/i18n') return new Response(JSON.stringify(CATALOG), { status: 200 })
          if (url === '/api/system' && system) return new Response(JSON.stringify(system), { status: 200 })
          return new Response('', { status: 503 })
        }),
      )
    }

    beforeEach(() => {
      browser.zone = 'Europe/Paris'
      browser.offset = 3600
    })

    it("says what the hour means in the browser's zone when the zones differ", async () => {
      serve({ timezone: 'UTC', utc_offset_seconds: 0 })
      const w = mountCard(payload())
      await flushPromises()
      expect(w.get('[data-update-hour-zone]').text()).toBe(
        'The device is on UTC, your browser on Europe/Paris: 03:00 on the device is 04:00 for you.',
      )
    })

    // Both times follow the clock setting: the device's hour used to be
    // written `3:00` whatever the setting, next to a browser time in `4:00 AM`.
    it('writes both times on the 12-hour clock when that is the setting', async () => {
      serve({ timezone: 'UTC', utc_offset_seconds: 0 })
      const w = mountCard(payload(), { clock_24h: false })
      await flushPromises()
      expect(w.get('[data-update-hour-zone]').text()).toContain('3:00 AM on the device is 4:00 AM for you.')
    })

    it('follows the hour being typed', async () => {
      serve({ timezone: 'UTC', utc_offset_seconds: 0 })
      const w = mountCard(payload())
      await flushPromises()
      await w.get('[data-update-hour]').setValue('23')
      expect(w.get('[data-update-hour-zone]').text()).toContain('23:00 on the device is 00:00 for you')
    })

    it('names an unknown device zone by its offset', async () => {
      serve({ timezone: null, utc_offset_seconds: 0 })
      const w = mountCard(payload())
      await flushPromises()
      expect(w.get('[data-update-hour-zone]').text()).toContain('The device is on UTC+00:00,')
    })

    it('says nothing when both are the same zone under two names', async () => {
      browser.zone = 'UTC'
      browser.offset = 0
      serve({ timezone: 'Etc/UTC', utc_offset_seconds: 0 })
      const w = mountCard(payload())
      await flushPromises()
      expect(w.find('[data-update-hour-zone]').exists()).toBe(false)
    })

    it('says nothing when the device could not be asked', async () => {
      serve(null)
      const w = mountCard(payload())
      await flushPromises()
      expect(w.find('[data-update-hour-zone]').exists()).toBe(false)
    })
  })
})
