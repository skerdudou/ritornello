import { ReorderList } from '@ritornello/ui'
import { flushPromises, mount } from '@vue/test-utils'
import AddLinksDialog from './AddLinksDialog.vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Entry, Job, ProbeLine } from './data'
import {
  CATALOG, cleanup, clickDialog, inDialog, LIST_URL, mountAdmin, mountPage, OTHER_URL, server, state, typeDialog, VIDEO_URL,
} from './harness'

/** One address per preset: the page ticks and names a preset by its address. */
const videoUrl = (preset: number): string => (preset === 1 ? VIDEO_URL : `${VIDEO_URL}&n=${preset}`)
const video = (preset: number, title = `Video ${preset}`): Entry => ({
  preset, url: videoUrl(preset), kind: 'video', title, channel: 'Chan', count: null,
})
const list = (preset: number): Entry => ({
  preset, url: LIST_URL, kind: 'playlist', title: `List ${preset}`, channel: null, count: 12,
})

function titles(w: Awaited<ReturnType<typeof mountAdmin>>['w']): string[] {
  return w.findAll('[data-entry-title]').map((i) => (i.element as HTMLInputElement).value)
}

describe('WebStreamingAdmin', () => {
  beforeEach(() => vi.unstubAllGlobals())
  afterEach(() => {
    vi.useRealTimers()
    cleanup()
  })

  // ---- the presets ----------------------------------------------------------

  it('lists the presets in order, by the number the server gave', async () => {
    const { w } = await mountAdmin({ entries: [video(2, 'B'), video(1, 'A'), list(3)] })
    expect(titles(w)).toEqual(['A', 'B', 'List 3'])
    expect(w.findAll('[data-entry-num]').map((n) => n.text())).toEqual(['1', '2', '3–14'])
    expect(w.text()).toContain('12 videos')
  })

  it('shows the numbers each row takes, and follows a move', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1), list(2), video(3)] })
    s.onPut = (p) => {
      if (p.op !== 'move') return
      const rows = [...s.data.entries]
      const [moved] = rows.splice(rows.findIndex((e) => e.url === p.url), 1)
      rows.splice(Number(p.to) - 1, 0, moved!)
      s.data.entries = rows.map((e, i) => ({ ...e, preset: i + 1 }))
    }
    const nums = () => w.findAll('[data-entry-num]').map((n) => n.text())
    expect(nums()).toEqual(['1', '2–13', '14'])
    await w.findAll('[data-entry-up]')[1]!.trigger('click')
    await flushPromises()
    expect(nums()).toEqual(['1–12', '13', '14'])
  })

  it('says how many videos of a capped playlist have no number', async () => {
    const capped: Entry = { ...list(1), count: 300 }
    const { w } = await mountAdmin({ entries: [capped, video(2), video(3)] })
    expect(w.findAll('[data-entry-num]').map((n) => n.text())).toEqual(['1–253', '254', '255'])
    expect(w.find('[data-entry-unnumbered]').text()).toBe('+47 without a number')
    expect(w.findAll('[data-entry-unnumbered]')).toHaveLength(1)
  })

  it('has no Save button', async () => {
    const { w } = await mountAdmin({ entries: [video(1)] })
    expect(w.find('[data-save]').exists()).toBe(false)
    expect(w.text()).not.toContain('Save')
  })

  it('removes a preset at once, by its number and link', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1), list(2)] })
    await w.findAll('[data-entry-delete]')[1]!.trigger('click')
    await flushPromises()
    expect(s.putsOf('remove')).toEqual([{ op: 'remove', preset: 2, url: LIST_URL }])
  })

  it('shows the refusal of an action, and reads the table again', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1)] })
    s.refusal = 'the presets changed meanwhile'
    const reads = s.gets()
    await w.find('[data-entry-delete]').trigger('click')
    await flushPromises()
    expect(w.find('[data-message]').text()).toContain('the presets changed meanwhile')
    expect(s.gets()).toBeGreaterThan(reads)
  })

  /** The drop handler the page hands the drag list. */
  function onMoveOf(w: Awaited<ReturnType<typeof mountAdmin>>['w']) {
    // `ReorderList` is generic, which `findComponent`'s typing cannot follow.
    return (
      w.findComponent(ReorderList as never) as unknown as { props(k: string): unknown }
    ).props('onMove') as (from: number, to: number, item: Entry) => unknown
  }

  it('moves by arrow and by drag, by number and link', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A'), video(2, 'B'), video(3, 'C')] })
    await w.findAll('[data-entry-down]')[0]!.trigger('click')
    await w.findAll('[data-entry-up]')[2]!.trigger('click')
    await onMoveOf(w)(0, 2, video(1, 'A'))
    await flushPromises()
    expect(s.putsOf('move')).toEqual([
      { op: 'move', preset: 1, url: videoUrl(1), to: 2 },
      { op: 'move', preset: 3, url: videoUrl(3), to: 2 },
      { op: 'move', preset: 1, url: videoUrl(1), to: 3 },
    ])
  })

  it('a drop names the row the finger held, and is answered once the plugin is', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A'), video(2, 'B'), video(3, 'C')] })
    // A poll during the drag: another page moved B to the top. The drag list
    // still counts the rows as they were, and hands over the row it held.
    s.data.entries = [{ ...video(2, 'B'), preset: 1 }, { ...video(1, 'A'), preset: 2 }, video(3, 'C')]
    // Any action reads again (this removal is not applied by the stand-in).
    await w.find('[data-entry-delete]').trigger('click')
    await flushPromises()
    expect(titles(w)).toEqual(['B', 'A', 'C'])
    // Hold the plugin's answer to the move.
    let release: () => void = () => {}
    const gate = new Promise<void>((r) => (release = r))
    const answer = s.spy.getMockImplementation() as (u: string, init?: RequestInit) => Promise<Response>
    s.spy.mockImplementation(async (u: string, init?: RequestInit) => {
      if (init?.method === 'PUT') await gate
      return answer(u, init)
    })
    const settled = vi.fn()
    const dropped = onMoveOf(w)(0, 2, video(1, 'A'))
    expect(dropped, 'the drag list waits for what it is handed').toBeInstanceOf(Promise)
    void (dropped as Promise<void>).then(settled)
    await flushPromises()
    expect(settled, 'answered before the plugin was').not.toHaveBeenCalled()
    expect(s.putsOf('move')).toEqual([{ op: 'move', preset: 1, url: videoUrl(1), to: 3 }])
    release()
    await flushPromises()
    expect(settled).toHaveBeenCalled()
  })

  it('the first row cannot go up and the last cannot go down', async () => {
    const { w } = await mountAdmin({ entries: [video(1, 'A'), video(2, 'B')] })
    expect(w.findAll('[data-entry-up]')[0]!.attributes('disabled')).toBeDefined()
    expect(w.findAll('[data-entry-down]')[1]!.attributes('disabled')).toBeDefined()
  })

  it('renames on Enter and on leaving the field, not while typing', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A'), video(2, 'B')] })
    const [first, second] = w.findAll('[data-entry-title]')
    await first!.trigger('focus')
    await first!.setValue('Alpha')
    expect(s.putsOf('rename'), 'typing sends nothing').toEqual([])
    await first!.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(s.putsOf('rename')).toEqual([{ op: 'rename', preset: 1, url: videoUrl(1), title: 'Alpha' }])
    // Leaving the field right after Enter says nothing more.
    await first!.trigger('blur')
    await flushPromises()
    expect(s.putsOf('rename')).toHaveLength(1)

    // Leaving a field that was not changed sends nothing; a changed one does.
    await second!.trigger('focus')
    await second!.trigger('blur')
    await flushPromises()
    expect(s.putsOf('rename')).toHaveLength(1)
    await second!.trigger('focus')
    await second!.setValue('  Beta  ')
    await second!.trigger('blur')
    await flushPromises()
    expect(s.putsOf('rename')[1]).toEqual({ op: 'rename', preset: 2, url: videoUrl(2), title: 'Beta' })
  })

  it('Escape and a blank title put the saved title back', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A')] })
    const input = w.find('[data-entry-title]')
    await input.trigger('focus')
    await input.setValue('Changed')
    await input.trigger('keydown', { key: 'Escape' })
    await input.trigger('blur')
    await flushPromises()
    expect(titles(w)).toEqual(['A'])

    await input.trigger('focus')
    await input.setValue('   ')
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(titles(w)).toEqual(['A'])
    expect(s.putsOf('rename'), 'nothing was sent for either').toEqual([])
  })

  it('keeps the sent title on screen until the re-read lands, and shows the saved one when refused', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A')] })
    // Hold every read back: the rename went out, its re-read has not landed.
    let release: () => void = () => {}
    const gate = new Promise<void>((r) => (release = r))
    const answer = s.spy.getMockImplementation() as (u: string, init?: RequestInit) => Promise<Response>
    s.spy.mockImplementation(async (u: string, init?: RequestInit) => {
      if (init?.method === undefined) await gate
      return answer(u, init)
    })
    const input = w.find('[data-entry-title]')
    await input.trigger('focus')
    await input.setValue('Alpha')
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(s.putsOf('rename')).toHaveLength(1)
    expect((input.element as HTMLInputElement).value, 'no flash back to the old title').toBe('Alpha')
    s.data.entries = [video(1, 'Alpha')]
    release()
    await flushPromises()
    expect((input.element as HTMLInputElement).value).toBe('Alpha')

    // A refused rename: the re-read brings the saved title back.
    s.spy.mockImplementation(answer)
    s.refusal = 'the presets changed meanwhile'
    await input.trigger('focus')
    await input.setValue('Beta')
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(s.putsOf('rename')).toHaveLength(2)
    expect((input.element as HTMLInputElement).value).toBe('Alpha')
  })

  it('ignores the Enter that validates an IME composition', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A')] })
    const input = w.find('[data-entry-title]')
    await input.trigger('focus')
    await input.setValue('かな')
    await input.trigger('keydown', { key: 'Enter', isComposing: true })
    await flushPromises()
    expect(s.putsOf('rename'), 'composition still in progress').toEqual([])
    expect((input.element as HTMLInputElement).value).toBe('かな')
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(s.putsOf('rename')).toEqual([{ op: 'rename', preset: 1, url: videoUrl(1), title: 'かな' }])
  })

  it('keeps the typed title while a poll arrives', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A')], targets: ['nas'] })
    const input = w.find('[data-entry-title]')
    await input.trigger('focus')
    await input.setValue('Typed')
    // Any action reads again: the table comes back with another title for that preset.
    s.data.entries = [video(1, 'Renamed elsewhere')]
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    expect((input.element as HTMLInputElement).value).toBe('Typed')
  })

  it('a ticked preset stays ticked when its number changes', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1, 'A'), video(2, 'B')], targets: ['nas'] })
    await w.findAll('[data-entry-select]')[1]!.setValue(true)
    // Another page moved B to the top.
    s.data.entries = [{ ...video(2, 'B'), preset: 1 }, { ...video(1, 'A'), preset: 2 }]
    await w.find('[data-entry-down]').trigger('click')
    await flushPromises()
    const boxes = w.findAll('[data-entry-select]').map((b) => (b.element as HTMLInputElement).checked)
    expect(titles(w)).toEqual(['B', 'A'])
    expect(boxes).toEqual([true, false])
  })

  // ---- adding links ---------------------------------------------------------

  const found = (kind: 'video' | 'playlist', present = false) => ({
    url: kind === 'video' ? VIDEO_URL : LIST_URL,
    kind,
    title: kind === 'video' ? 'The video' : 'The playlist',
    channel: null,
    count: kind === 'video' ? null : 12,
    site: kind === 'video' ? 'Youtube' : 'YoutubeTab',
    identity: null,
    present,
  })

  async function openAdd(w: Awaited<ReturnType<typeof mountAdmin>>['w']): Promise<void> {
    await w.find('[data-add-links]').trigger('click')
    await flushPromises()
  }

  it('opens the add dialog from the presets card, sends the links as one probe, and closes', async () => {
    const { w, s } = await mountAdmin()
    expect(inDialog('[data-links]'), 'closed at first').toBeNull()
    await openAdd(w)
    expect(inDialog('[data-add-submit]')!.hasAttribute('disabled'), 'blank: nothing to send').toBe(true)
    await typeDialog('[data-links]', `${VIDEO_URL}\nnot a link\n\n${OTHER_URL}`)
    await clickDialog('[data-add-submit]')
    expect(s.putsOf('probe')).toHaveLength(1)
    expect((s.putsOf('probe')[0] as { text: string }).text).toBe(`${VIDEO_URL}\nnot a link\n\n${OTHER_URL}`)
    expect(inDialog('[data-links]'), 'closed after Ok').toBeNull()
    // Opened again, the field is empty.
    await openAdd(w)
    expect((inDialog('[data-links]') as HTMLTextAreaElement).value).toBe('')
  })

  it('keeps the dialog open with the refusal when the plugin refuses the links', async () => {
    const { w, s } = await mountAdmin()
    s.refusal = '50 links at most at a time'
    await openAdd(w)
    await typeDialog('[data-links]', VIDEO_URL)
    await clickDialog('[data-add-submit]')
    expect(inDialog('[data-add-error]')!.textContent).toContain('50 links at most at a time')
    expect((inDialog('[data-links]') as HTMLTextAreaElement).value, 'what was pasted stays').toBe(VIDEO_URL)
  })

  it('shows waiting, reading and failed lines after the presets, without a number', async () => {
    const results: ProbeLine[] = [
      { id: 2, line: 'not a link', state: 'error', code: 'not_a_url' },
      { id: 3, line: 'https://www.youtube.com/live/jNQXAC9IVRw', state: 'error', code: 'live_stream' },
      { id: 4, line: 'https://studio.youtube.com/x', state: 'error', code: 'foreign_host', detail: 'studio.youtube.com' },
      { id: 5, line: 'http://192.168.1.1/x', state: 'error', code: 'local_network', detail: '192.168.1.1' },
      { id: 6, line: OTHER_URL, state: 'error', code: 'already_present' },
      { id: 7, line: 'https://x/y', state: 'error', code: 'table_full' },
      { id: 8, line: 'https://x/z', state: 'error', code: 'save_failed' },
      { id: 9, line: 'https://x/w', state: 'probing' },
      { id: 10, line: 'https://x/v', state: 'pending' },
    ]
    const { w } = await mountAdmin({ entries: [video(1)], probe: { running: true, results } })
    const rows = w.findAll('[data-probe-line]')
    expect(rows).toHaveLength(9)
    // After the presets: the table's own rows come first in the document.
    const preset = w.find('[data-entry-row]').element
    expect(preset.compareDocumentPosition(rows[0]!.element) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(w.findAll('[data-entry-row]'), 'a line is not a preset row').toHaveLength(1)
    expect(w.findAll('[data-entry-num]'), 'no number on a line').toHaveLength(1)
    expect(w.findAll('[data-entry-select]'), 'no checkbox on a line').toHaveLength(1)
    const errors = w.findAll('[data-probe-error]').map((e) => e.text())
    expect(errors).toHaveLength(7)
    expect(errors[0]).toContain('not a link')
    expect(errors[0]).toContain('this is not a link')
    expect(errors[1]).toContain('live streams are not supported')
    expect(errors[2]).toContain('not a supported link (studio.youtube.com)')
    expect(errors[3]).toContain('links to the local network are refused (192.168.1.1)')
    expect(errors[4]).toContain(CATALOG.fault_already_present)
    expect(errors[5]).toContain(CATALOG.fault_table_full)
    expect(errors[6]).toContain(CATALOG.fault_save_failed)
    expect(w.find('[data-line-probing]').text()).toContain(CATALOG.line_probing)
    expect(w.find('[data-line-waiting]').text()).toContain(CATALOG.line_waiting)
    expect(w.find('[data-line-probing]').attributes('role')).toBe('status')
  })

  it('offers both kinds for a two-choice line, the one already present greyed, and sends the choice by line and link', async () => {
    const { w, s } = await mountAdmin({
      probe: { running: false, results: [{ id: 4, line: `${VIDEO_URL}&list=PLx`, state: 'found', choices: [found('video', true), found('playlist')] }] },
    })
    const video = w.find('[data-add-choice="video"]')
    const playlist = w.find('[data-add-choice="playlist"]')
    expect(video.attributes('disabled')).toBeDefined()
    expect(video.text()).toBe(CATALOG.fault_already_present)
    expect(playlist.attributes('disabled')).toBeUndefined()
    expect(playlist.text()).toBe(CATALOG.keep_playlist)
    await video.trigger('click')
    await flushPromises()
    expect(s.putsOf('choose'), 'a greyed button sends nothing').toEqual([])
    await playlist.trigger('click')
    await flushPromises()
    expect(s.putsOf('choose')).toEqual([{ op: 'choose', line: 4, url: LIST_URL }])
  })

  it('labels the video choice "Keep the video"', async () => {
    const { w } = await mountAdmin({
      probe: { running: false, results: [{ id: 4, line: VIDEO_URL, state: 'found', choices: [found('video'), found('playlist')] }] },
    })
    expect(w.find('[data-add-choice="video"]').text()).toBe(CATALOG.keep_video)
  })

  it('dismisses a line by its id', async () => {
    const { w, s } = await mountAdmin({
      probe: { running: false, results: [{ id: 3, line: 'x', state: 'error', code: 'not_a_url' }, { id: 8, line: 'y', state: 'pending' }] },
    })
    await w.findAll('[data-line-dismiss]')[1]!.trigger('click')
    await flushPromises()
    expect(s.putsOf('dismiss')).toEqual([{ op: 'dismiss', line: 8 }])
  })

  it('a frozen add dialog cannot submit', async () => {
    // The page cannot reach this state (the button is gated), so the dialog is mounted on its own.
    const w = mount(AddLinksDialog, {
      props: { t: (k: string) => CATALOG[k] ?? k, open: true, busy: false, error: '', frozen: true },
      attachTo: document.body,
    })
    await flushPromises()
    await typeDialog('[data-links]', VIDEO_URL)
    expect(inDialog('[data-add-submit]')!.hasAttribute('disabled')).toBe(true)
    w.unmount()
  })

  it('has no "Add links" card any more', async () => {
    const { w } = await mountAdmin()
    expect(w.find('[data-links]').exists()).toBe(false)
    expect(w.find('[data-probe]').exists()).toBe(false)
    expect(w.findAll('[data-add-links]')).toHaveLength(1)
  })

  it('shows the empty state only when there is neither a preset nor a line', async () => {
    const { w } = await mountAdmin({ probe: { running: false, results: [{ id: 1, line: 'x', state: 'pending' }] } })
    expect(w.find('[data-entries-empty]').exists()).toBe(false)
    expect(w.find('[data-probe-line]').exists()).toBe(true)
  })

  it('shows the site of a preset', async () => {
    const { w } = await mountAdmin({ entries: [{ ...list(1), site: 'BandcampAlbum' }, { ...video(2), site: 'Soundcloud' }] })
    const details = w.findAll('[data-entry-detail]').map((d) => d.text())
    expect(details[0]).toMatch(/^BandcampAlbum\s+·\s+playlist/)
    expect(details[1]).toMatch(/^Soundcloud\s+·\s+video\s+·\s+Chan/)
  })

  it('shows no site for a preset saved without one', async () => {
    const { w } = await mountAdmin({ entries: [video(1)] })
    expect(w.find('[data-entry-site]').exists()).toBe(false)
    expect(w.find('[data-entry-detail]').text()).toMatch(/^video/)
  })

  // ---- downloading ----------------------------------------------------------

  it('greys "Download" out with a reason when no share can receive a download', async () => {
    const { w } = await mountAdmin({ entries: [video(1)], targets: [] })
    await w.find('[data-entry-select]').setValue(true)
    expect(w.find('[data-download]').attributes('disabled')).toBeDefined()
    expect(w.text()).toContain(CATALOG.no_writable_share)
  })

  it('offers Download with a selection and a share, whatever else happened', async () => {
    const { w } = await mountAdmin({ entries: [video(1), video(2)], targets: ['nas'] })
    expect(w.find('[data-download]').attributes('disabled')).toBeDefined()
    await w.findAll('[data-entry-select]')[1]!.setValue(true)
    expect(w.find('[data-download]').attributes('disabled')).toBeUndefined()
    // A title typed and not sent does not block it.
    await w.find('[data-entry-title]').setValue('edited')
    expect(w.find('[data-download]').attributes('disabled')).toBeUndefined()
  })

  it('downloads the ticked presets by number and link, to the last target', async () => {
    const { w, s } = await mountAdmin({
      entries: [video(1), video(2), video(3)],
      targets: ['nas', 'other'],
      last_target: { root: 'nas', path: 'rock' },
      default_names: { 1: 'Video 1', 2: 'Video 2', 3: 'Video 3' },
    })
    await w.findAll('[data-entry-select]')[0]!.setValue(true)
    await w.findAll('[data-entry-select]')[2]!.setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()

    // The remembered folder is listed at once.
    expect(s.putsOf('list_dirs')).toEqual([{ op: 'list_dirs', target: { root: 'nas', path: 'rock' } }])
    expect(inDialog('[data-share="nas"]')).not.toBeNull()
    expect(inDialog('[data-share="other"]')).not.toBeNull()
    await clickDialog('[data-next]')
    await clickDialog('[data-download-here]')

    expect(s.putsOf('download')).toEqual([
      {
        op: 'download', items: [{ preset: 1, url: videoUrl(1) }, { preset: 3, url: videoUrl(3) }], target: { root: 'nas', path: 'rock' },
        format: 'original', cover: 'separate', names: { 1: 'Video 1', 3: 'Video 3' }, trims: {},
      },
    ])
  })

  it('walks down the folders, makes a new one, and says what `$` does', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: ['nas'] })
    s.onPut = (p) => {
      if (p.op === 'list_dirs' || p.op === 'create_dir') {
        const target = p.target as { root: string; path: string }
        const created = p.op === 'create_dir' ? [String(p.name)] : []
        s.data.explore = {
          busy: false,
          error: null,
          listing: { target, names: target.path === '' ? ['rock', 'jazz', ...created] : created },
        }
      }
    }
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    // Several shares would be offered; with one, it is already chosen.
    expect(s.putsOf('list_dirs')[0]).toEqual({ op: 'list_dirs', target: { root: 'nas', path: '' } })
    expect(inDialog('[data-dir="rock"]')).not.toBeNull()
    expect(inDialog('[data-dollar-note]')!.textContent).toContain('$')

    await clickDialog('[data-dir="rock"]')
    expect(s.putsOf('list_dirs')[1]).toEqual({ op: 'list_dirs', target: { root: 'nas', path: 'rock' } })
    await typeDialog('[data-new-folder]', 'live')
    await clickDialog('[data-create-folder]')
    expect(s.putsOf('create_dir')).toEqual([
      { op: 'create_dir', target: { root: 'nas', path: 'rock' }, name: 'live' },
    ])
    // Confirmed (its parent lists it): the dialog goes into it.
    expect(s.putsOf('list_dirs')[2]).toEqual({ op: 'list_dirs', target: { root: 'nas', path: 'rock/live' } })
    expect(inDialog('[data-where]')!.textContent).toContain('nas/rock/live')

    await clickDialog('[data-up]')
    expect(s.putsOf('list_dirs')[3]).toEqual({ op: 'list_dirs', target: { root: 'nas', path: 'rock' } })
  })

  it('enters a new folder only once the plugin confirms it, and not when it refuses', async () => {
    vi.useFakeTimers()
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: ['nas'] })
    const parent = { root: 'nas', path: '' }
    s.onPut = (p) => {
      if (p.op === 'list_dirs') s.data.explore = { busy: false, error: null, listing: { target: p.target as typeof parent, names: ['rock'] } }
      // Being made: the plugin still lists the parent as it was.
      if (p.op === 'create_dir') s.data.explore = { busy: true, error: null, listing: { target: parent, names: ['rock'] } }
    }
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await vi.advanceTimersByTimeAsync(10)
    await typeDialog('[data-new-folder]', 'live')
    await clickDialog('[data-create-folder]')
    expect(s.putsOf('list_dirs'), 'not before it exists').toHaveLength(1)
    expect(inDialog('[data-where]')!.textContent).not.toContain('live')

    // Made: the next read lists it in its parent.
    s.data.explore = { busy: false, error: null, listing: { target: parent, names: ['live', 'rock'] } }
    await vi.advanceTimersByTimeAsync(1100)
    expect(s.putsOf('list_dirs')[1]).toEqual({ op: 'list_dirs', target: { root: 'nas', path: 'live' } })

    // Refused (it already exists, say): the dialog stays where it is.
    await clickDialog('[data-up]')
    await vi.advanceTimersByTimeAsync(10)
    s.onPut = (p) => {
      if (p.op === 'list_dirs') s.data.explore = { busy: false, error: null, listing: { target: p.target as typeof parent, names: ['live', 'rock'] } }
      if (p.op === 'create_dir') s.data.explore = { busy: false, error: { code: 'io', detail: 'File exists (os error 17)' }, listing: null }
    }
    const before = s.putsOf('list_dirs').length
    await typeDialog('[data-new-folder]', 'rock')
    await clickDialog('[data-create-folder]')
    await vi.advanceTimersByTimeAsync(3100)
    expect(s.putsOf('list_dirs')).toHaveLength(before)
    expect(inDialog('[data-explore-error]')!.textContent).toContain('File exists')

    // Answered with a listing that does not hold it: not entered either.
    s.onPut = (p) => {
      if (p.op === 'create_dir') s.data.explore = { busy: false, error: null, listing: { target: parent, names: ['live', 'rock'] } }
    }
    await typeDialog('[data-new-folder]', 'jazz')
    await clickDialog('[data-create-folder]')
    await vi.advanceTimersByTimeAsync(3100)
    expect(s.putsOf('list_dirs')).toHaveLength(before)
  })

  it('offers the formats, the last one chosen, and mp3 only with ffmpeg', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: ['nas'], last_format: 'm4a', last_cover: 'embedded' })
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    // The last format is the one chosen: its help says so.
    expect(inDialog('[data-format-help]')!.textContent).toContain(CATALOG.format_m4a_help)
    expect((inDialog('[data-format="mp3"]') as HTMLButtonElement).disabled).toBe(false)
    expect(inDialog('[data-mp3-unavailable]')).toBeNull()
    await clickDialog('[data-format="mp3"]')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]).toMatchObject({ format: 'mp3', cover: 'embedded' })
  })

  it('does not offer mp3 without ffmpeg, says the command, and falls back from a remembered mp3', async () => {
    const caps = { ...state().capabilities, ffmpeg: null, ffmpeg_hint: 'sudo apt install ffmpeg' }
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: ['nas'], last_format: 'mp3', capabilities: caps })
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect((inDialog('[data-format="mp3"]') as HTMLButtonElement).disabled).toBe(true)
    expect(inDialog('[data-mp3-unavailable]')!.textContent).toContain('sudo apt install ffmpeg')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]).toMatchObject({ format: 'original' })
  })

  it('asks where each track\'s cover goes, for a playlist too, and says what the folder gets', async () => {
    // The regression: a playlist alone was not asked, its tracks got no
    // picture of their own.
    const { w, s } = await mountAdmin({ entries: [list(1), video(2)], targets: ['nas'], last_cover: 'separate' })
    await w.findAll('[data-entry-select]')[0]!.setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect(inDialog('[data-cover-help]')!.textContent).toContain(CATALOG.cover_help_playlist)
    await clickDialog('[data-cover="embedded"]')
    expect(inDialog('[data-cover="embedded"]')!.getAttribute('aria-pressed')).toBe('true')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]).toMatchObject({ items: [{ preset: 1, url: LIST_URL }], cover: 'embedded' })
    cleanup()
    const again = await mountAdmin({ entries: [list(1), video(2)], targets: ['nas'] })
    await again.w.findAll('[data-entry-select]')[1]!.setValue(true)
    await again.w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect(inDialog('[data-cover-help]')!.textContent).toContain(CATALOG.cover_help)
    expect(inDialog('[data-cover-help]')!.textContent).not.toContain('cover.jpg')
  })

  it('offers a playlist its folder\'s picture alone, never a single video, and says where a video\'s goes then', async () => {
    const coversOffered = () => [...document.querySelectorAll('[data-cover]')].map((b) => b.getAttribute('data-cover'))
    // A playlist with a video: three choices, the folder's sent as chosen.
    const { w, s } = await mountAdmin({ entries: [list(1), video(2)], targets: ['nas'], last_cover: 'separate' })
    await w.findAll('[data-entry-select]')[0]!.setValue(true)
    await w.findAll('[data-entry-select]')[1]!.setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect(coversOffered()).toEqual(['embedded', 'separate', 'folder'])
    expect(inDialog('[data-cover="folder"]')!.textContent).toContain(CATALOG.cover_folder)
    expect(inDialog('[data-cover-folder-video]')).toBeNull()
    await clickDialog('[data-cover="folder"]')
    expect(inDialog('[data-cover="folder"]')!.getAttribute('aria-pressed')).toBe('true')
    // The video of the batch has no folder: where its picture goes is said.
    expect(inDialog('[data-cover-folder-video]')!.textContent).toContain(CATALOG.cover_help_folder_video)
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]).toMatchObject({ items: [{ preset: 1, url: LIST_URL }, { preset: 2, url: videoUrl(2) }], cover: 'folder' })
    cleanup()
    // A playlist alone: nothing to say about a video.
    const alone = await mountAdmin({ entries: [list(1)], targets: ['nas'], last_cover: 'folder' })
    await alone.w.findAll('[data-entry-select]')[0]!.setValue(true)
    await alone.w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect(inDialog('[data-cover="folder"]')!.getAttribute('aria-pressed')).toBe('true')
    expect(inDialog('[data-cover-folder-video]')).toBeNull()
    cleanup()
    // Videos only, the last choice the folder's: not offered, beside instead.
    const videos = await mountAdmin({ entries: [video(1)], targets: ['nas'], last_cover: 'folder' })
    await videos.w.findAll('[data-entry-select]')[0]!.setValue(true)
    await videos.w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect(coversOffered()).toEqual(['embedded', 'separate'])
    expect(inDialog('[data-cover="separate"]')!.getAttribute('aria-pressed')).toBe('true')
    await clickDialog('[data-download-here]')
    expect(videos.s.putsOf('download')[0]).toMatchObject({ cover: 'separate' })
  })

  it('separates where from how: two steps, the destination in sight, nothing lost going back', async () => {
    const { w, s } = await mountAdmin({
      entries: [video(1)],
      targets: ['nas', 'other'],
      last_target: { root: 'nas', path: 'rock' },
    })
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    // Step 1: the browser, no option, no download yet.
    expect(inDialog('[data-step-where]')).not.toBeNull()
    expect(inDialog('[data-format="m4a"]')).toBeNull()
    expect(inDialog('[data-download-here]')).toBeNull()
    expect(inDialog('[data-step]')!.textContent).toContain(CATALOG.dlg_step_where)

    await clickDialog('[data-next]')
    expect(inDialog('[data-step-where]')).toBeNull()
    expect(inDialog('[data-destination]')!.textContent).toContain('nas/rock')
    await clickDialog('[data-format="m4a"]')
    // Back to the folders, another share, and forward again: the format stays.
    await clickDialog('[data-change-target]')
    await clickDialog('[data-share="other"]')
    await clickDialog('[data-next]')
    expect(inDialog('[data-destination]')!.textContent).toContain('other')
    expect(inDialog('[data-format="m4a"]')!.getAttribute('aria-pressed')).toBe('true')
    await clickDialog('[data-back]')
    expect(inDialog('[data-step-where]')).not.toBeNull()
    await clickDialog('[data-next]')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]).toMatchObject({ target: { root: 'other', path: '' }, format: 'm4a' })

    // Opened again: on the first step.
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    expect(inDialog('[data-step-where]')).not.toBeNull()
  })

  it('prefills each name with the plugin\'s and sends what was typed', async () => {
    // The plugin's names, not the titles: the page computes none itself.
    const { w, s } = await mountAdmin({
      entries: [video(1, 'Me at the zoo?'), list(2)],
      targets: ['nas'],
      default_names: { 1: 'Me at the zoo_', 2: 'List 2' },
    })
    await w.findAll('[data-entry-select]')[0]!.setValue(true)
    await w.findAll('[data-entry-select]')[1]!.setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect((inDialog('[data-name="1"]') as HTMLInputElement).value).toBe('Me at the zoo_')
    expect((inDialog('[data-name="2"]') as HTMLInputElement).placeholder).toBe(CATALOG.name_playlist_hint)
    await typeDialog('[data-name="1"]', 'Zoo, first video')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]).toMatchObject({ names: { 1: 'Zoo, first video', 2: 'List 2' } })
  })

  it('downloads the presets as they were when the dialog opened, whatever a poll brings meanwhile', async () => {
    const { w, s } = await mountAdmin({
      entries: [video(1), video(2), video(3)],
      targets: ['nas'],
      default_names: { 1: 'Video 1', 2: 'Video 2', 3: 'Video 3' },
    })
    await w.findAll('[data-entry-select]')[0]!.setValue(true)
    await w.findAll('[data-entry-select]')[2]!.setValue(true)
    // Another page removed preset 2: the read the dialog's opening asks for
    // brings preset 3 as number 2.
    s.data.entries = [video(1), { ...video(3), preset: 2 }]
    s.data.default_names = { 1: 'Video 1', 2: 'Video 3' }
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    expect(w.findAll('[data-entry-num]').map((n) => n.text()), 'the poll landed').toEqual(['1', '2'])
    await clickDialog('[data-next]')
    await clickDialog('[data-download-here]')
    // The numbers the dialog keyed its names by: the plugin judges them (`stale`).
    expect(s.putsOf('download')[0]).toMatchObject({
      items: [{ preset: 1, url: videoUrl(1) }, { preset: 3, url: videoUrl(3) }],
      names: { 1: 'Video 1', 3: 'Video 3' },
    })
  })

  /** The dialog opened on its options for the presets given, all ticked. */
  async function optionsFor(over: Parameters<typeof mountAdmin>[0]) {
    const mounted = await mountAdmin({ targets: ['nas'], ...over })
    for (const box of mounted.w.findAll('[data-entry-select]')) await box.setValue(true)
    await mounted.w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    return mounted
  }

  it('offers a cut for a single video only and sends the part typed', async () => {
    const { s } = await optionsFor({ entries: [video(1), list(2), video(3)] })
    expect(inDialog('[data-trim="1"]')).not.toBeNull()
    expect(inDialog('[data-trim="2"]'), 'a playlist is never cut').toBeNull()
    expect(inDialog('[data-trim-help]')!.textContent).toBe(CATALOG.trim_help)
    await typeDialog('[data-trim-start="1"]', '1:23')
    await typeDialog('[data-trim-end="1"]', '5:00')
    // Video 3 is left whole: a start of 0 alone is no cut.
    await typeDialog('[data-trim-start="3"]', '0:00')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]!.trims).toEqual({ 1: { start_ms: 83_000, end_ms: 300_000 } })
  })

  it('sends one bound alone, the start or the end', async () => {
    const { s } = await optionsFor({ entries: [video(1), video(2)] })
    await typeDialog('[data-trim-start="1"]', '90')
    await typeDialog('[data-trim-end="2"]', '1:00:00')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]!.trims).toEqual({ 1: { start_ms: 90_000 }, 2: { end_ms: 3_600_000 } })
  })

  it('sends a fraction of a second, with a point or a comma, in milliseconds', async () => {
    const { s } = await optionsFor({ entries: [video(1)] })
    await typeDialog('[data-trim-start="1"]', '1:30,25')
    await typeDialog('[data-trim-end="1"]', '2:00.5')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]!.trims).toEqual({ 1: { start_ms: 90_250, end_ms: 120_500 } })
  })

  it('the cut fields open the standard keyboard', async () => {
    await optionsFor({ entries: [video(1)] })
    expect(inDialog('[data-trim-start="1"]')!.hasAttribute('inputmode')).toBe(false)
    expect(inDialog('[data-trim-end="1"]')!.hasAttribute('inputmode')).toBe(false)
  })

  it('a long format or cover label wraps inside its button', async () => {
    await optionsFor({ entries: [video(1)] })
    const buttons = [...document.querySelectorAll('[data-format], [data-cover]')]
    expect(buttons.length).toBeGreaterThan(0)
    for (const b of buttons) {
      expect(b.classList.contains('max-md:whitespace-normal'), b.outerHTML).toBe(true)
      // Unprefixed, h-auto would replace the kit's h-8 and grow the desktop buttons.
      expect(b.classList.contains('h-auto'), b.outerHTML).toBe(false)
      expect(b.classList.contains('whitespace-normal'), b.outerHTML).toBe(false)
    }
  })

  it('the cut fields keep their desktop width', async () => {
    await optionsFor({ entries: [video(1)] })
    for (const sel of ['[data-trim-start="1"]', '[data-trim-end="1"]']) {
      expect(inDialog(sel)!.classList.contains('w-24'), sel).toBe(true)
    }
  })

  it('says what is wrong with a time and does not download until it is right', async () => {
    const { s } = await optionsFor({ entries: [video(1)] })
    const button = () => inDialog('[data-download-here]') as HTMLButtonElement
    await typeDialog('[data-trim-start="1"]', '1:75')
    expect(inDialog('[data-trim-error="1"]')!.textContent!.trim()).toBe(CATALOG.trim_invalid)
    expect(button().disabled).toBe(true)
    await typeDialog('[data-trim-start="1"]', '2:00')
    await typeDialog('[data-trim-end="1"]', '1:00')
    expect(inDialog('[data-trim-error="1"]')!.textContent!.trim()).toBe(CATALOG.trim_order)
    expect(button().disabled).toBe(true)
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')).toHaveLength(0)
    await typeDialog('[data-trim-end="1"]', '')
    expect(inDialog('[data-trim-error="1"]')).toBeNull()
    expect(button().disabled).toBe(false)
  })

  it('does not offer a cut without ffmpeg, and says the command', async () => {
    const caps = { ...state().capabilities, ffmpeg: null, ffmpeg_hint: 'sudo apt install ffmpeg' }
    const { s } = await optionsFor({ entries: [video(1)], capabilities: caps })
    expect((inDialog('[data-trim-start="1"]') as HTMLInputElement).disabled).toBe(true)
    expect((inDialog('[data-trim-end="1"]') as HTMLInputElement).disabled).toBe(true)
    expect(inDialog('[data-trim-unavailable]')!.textContent).toContain('sudo apt install ffmpeg')
    expect(inDialog('[data-trim-help]')).toBeNull()
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[0]!.trims).toEqual({})
  })

  it('opens again with every video whole', async () => {
    const { w, s } = await optionsFor({ entries: [video(1)] })
    await typeDialog('[data-trim-start="1"]', '10')
    await clickDialog('[data-download-here]')
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    await clickDialog('[data-next]')
    expect((inDialog('[data-trim-start="1"]') as HTMLInputElement).value).toBe('')
    await clickDialog('[data-download-here]')
    expect(s.putsOf('download')[1]!.trims).toEqual({})
  })

  it('says why a share cannot be listed, in the catalog\'s words', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: ['nas'] })
    s.onPut = (p) => {
      if (p.op === 'list_dirs') s.data.explore = { busy: false, listing: null, error: { code: 'not_mounted' } }
    }
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    expect(inDialog('[data-explore-error]')!.textContent).toContain('this share is not mounted')
  })

  it('keeps a dialog open on a click outside, with what was typed, and closes it by its cross', async () => {
    const { w } = await mountAdmin({ entries: [video(1)], targets: ['nas'] })
    // reka-ui listens for outside clicks from the next task on.
    const outside = async (): Promise<void> => {
      await new Promise((r) => setTimeout(r, 5))
      for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']) {
        document.body.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }))
      }
      await flushPromises()
    }
    await w.find('[data-add-links]').trigger('click')
    await flushPromises()
    await typeDialog('[data-links]', VIDEO_URL)
    await outside()
    expect((inDialog('[data-links]') as HTMLTextAreaElement | null)?.value).toBe(VIDEO_URL)
    await clickDialog('[data-slot="dialog-close"]')
    expect(inDialog('[data-links]')).toBeNull()

    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    expect(inDialog('[data-step-where]')).not.toBeNull()
    await outside()
    expect(inDialog('[data-step-where]')).not.toBeNull()
    await clickDialog('[data-slot="dialog-close"]')
    expect(inDialog('[data-step-where]')).toBeNull()
  })

  // ---- the downloads --------------------------------------------------------

  it('says what a row did otherwise than asked, and that it is converting', async () => {
    const job: Job = {
      id: 8,
      presets: [1],
      target: { root: 'nas', path: '' },
      state: 'running',
      rows: [
        { preset: 1, id: 'a', title: 'Kept', state: 'done', notes: [{ code: 'no_ffmpeg' }, { code: 'cover_beside' }] },
        { preset: 1, id: 'b', title: 'Failed conversion', state: 'done', notes: [{ code: 'conversion_failed', detail: 'Unknown encoder' }] },
        { preset: 1, id: 'c', title: 'Turning', state: 'converting' },
        { preset: 1, id: 'd', title: 'There', state: 'done', notes: [{ code: 'already_present' }, { code: 'converted_name_taken' }, { code: 'cover_name_taken' }] },
      ],
    }
    const { w } = await mountAdmin({ jobs: [job] })
    const rows = w.findAll('[data-job-row]').map((r) => r.text())
    expect(rows[0]).toContain(CATALOG.note_no_ffmpeg)
    expect(rows[0]).toContain(CATALOG.note_cover_beside)
    expect(rows[1]).toContain('the conversion failed, kept in the site\'s format: Unknown encoder')
    expect(rows[2]).toContain(CATALOG.state_converting)
    expect(rows[3]).toContain(CATALOG.note_already_present)
    expect(rows[3]).toContain(CATALOG.note_converted_name_taken)
    expect(rows[3]).toContain(CATALOG.note_cover_name_taken)
  })

  it('shows each video of a job with its state and a reason, and cancels', async () => {
    const job: Job = {
      id: 7,
      presets: [1],
      target: { root: 'nas', path: 'rock' },
      state: 'running',
      rows: [
        { preset: 1, id: 'a', title: 'Done one', state: 'done', percent: 100 },
        { preset: 1, id: 'b', title: 'Broken one', state: 'failed', detail: { code: 'failed', detail: 'ERROR: Video unavailable' } },
        { preset: 1, id: 'c', title: 'Skipped one', state: 'skipped', detail: { code: 'unavailable' } },
        { preset: 1, id: 'd', title: 'Going one', state: 'running', percent: 42 },
        { preset: 1, id: 'e', title: 'Cancelled one', state: 'cancelled' },
        { preset: 9, id: '', title: '', state: 'failed', detail: { code: 'no_such_preset' } },
      ],
    }
    const { w, s } = await mountAdmin({ jobs: [job] })
    const rows = w.findAll('[data-job-row]').map((r) => r.text())
    expect(rows[0]).toContain('done')
    expect(rows[1]).toContain('failed')
    // The tool's own line stays raw, behind a translated sentence.
    expect(rows[1]).toContain('yt-dlp: ERROR: Video unavailable')
    expect(rows[2]).toContain('skipped')
    expect(rows[2]).toContain('unavailable')
    expect(rows[5]).toContain('Preset 9')
    expect(rows[5]).toContain('no such preset')
    // The space is there: a lone leading space in a `<template>` once
    // vanished at compile time, and "running42%" was shown.
    expect(rows[3]).toContain(`${CATALOG.state_running} 42%`)
    expect(rows[4]).toContain('cancelled')
    expect(w.find('[data-job]').text()).toContain('Download 7 to nas/rock')
    await w.find('[data-job-cancel]').trigger('click')
    expect(s.putsOf('cancel')).toEqual([{ op: 'cancel', job: 7 }])
  })

  it('says what a queued download holds before its turn comes', async () => {
    // "Download 10 to music/Anne, queued", and nothing of its content.
    const { w } = await mountAdmin({
      jobs: [{
        id: 10, presets: [1, 2], target: { root: 'music', path: 'Anne' }, state: 'queued', rows: [],
        unreached: [
          { preset: 1, title: 'A song', kind: 'video', count: null },
          { preset: 2, title: 'An album', kind: 'playlist', count: 80 },
        ],
      }],
    })
    expect(w.find('[data-job-count]').text()).toBe('81 videos')
    expect(w.findAll('[data-job-unreached]'), 'an album: folded').toHaveLength(0)
    expect(w.find('[data-job-bar]').exists(), 'not started').toBe(false)
    const fold = w.find('[data-job-fold]')
    expect(fold.attributes('aria-expanded')).toBe('false')
    await fold.trigger('click')
    expect(w.findAll('[data-job-unreached]').map((r) => r.findAll('span').map((x) => x.text()))).toEqual([
      ['A song', 'waiting'], ['An album', '80 videos', 'waiting'],
    ])
  })

  it('says where a whole running download stands, folded or not', async () => {
    const row = (i: number, state: Job['rows'][number]['state'], percent?: number) =>
      ({ preset: 1, id: `v${i}`, title: `Track ${i}`, state, percent })
    const { w } = await mountAdmin({
      jobs: [{
        id: 3, presets: [1, 2], target: { root: 'nas', path: '' }, state: 'running',
        rows: [
          row(1, 'done', 100), row(2, 'failed'), row(3, 'skipped'), row(4, 'running', 50),
          ...[5, 6, 7, 8, 9].map((i) => row(i, 'pending')),
        ],
        unreached: [{ preset: 2, title: 'Last', kind: 'video', count: null }],
      }],
    })
    // Three over and half of the fourth, of ten.
    expect(w.find('[data-job-progress]').text()).toBe('3 of 10, 35%')
    expect(w.find('[data-job-bar]').attributes('aria-valuenow')).toBe('35')
    expect(w.find('[data-job-failed]').text()).toBe('1 failed')
    // Folded: the track in progress alone, under its own title.
    expect(w.findAll('[data-job-row]').map((r) => r.findAll('span').map((x) => x.text()))).toEqual([['Track 4', 'running 50%']])
    await w.find('[data-job-fold]').trigger('click')
    expect(w.findAll('[data-job-row]')).toHaveLength(9)
    expect(w.findAll('[data-job-unreached]')).toHaveLength(1)
  })

  it('leaves a single track without a count, a bar or a fold', async () => {
    const { w } = await mountAdmin({
      jobs: [{ id: 1, presets: [1], target: { root: 'nas', path: '' }, state: 'running', rows: [{ preset: 1, id: 'a', title: 'One', state: 'running', percent: 42 }] }],
    })
    for (const part of ['count', 'progress', 'bar', 'fold']) expect(w.find(`[data-job-${part}]`).exists(), part).toBe(false)
    expect(w.find('[data-job-row]').text()).toContain('running 42%')
  })

  it('offers no cancel for a job that is over', async () => {
    const { w } = await mountAdmin({
      jobs: [{ id: 1, presets: [1], target: { root: 'nas', path: '' }, state: 'failed', detail: { code: 'not_mounted' }, rows: [] }],
    })
    expect(w.find('[data-job-cancel]').exists()).toBe(false)
    expect(w.find('[data-job]').text()).toContain('this share is not mounted')
  })

  it('clears the downloads that are over, and offers it only when there is one', async () => {
    const at = { root: 'nas', path: '' }
    const { w, s } = await mountAdmin({
      entries: [video(1)],
      jobs: [{ id: 1, presets: [1], target: at, state: 'running', rows: [] }],
    })
    expect(w.find('[data-jobs-clear]').exists(), 'nothing over: nothing to clear').toBe(false)
    s.data.jobs = [
      { id: 1, presets: [1], target: at, state: 'running', rows: [] },
      { id: 2, presets: [1], target: at, state: 'done', rows: [] },
    ]
    await w.find('[data-entry-delete]').trigger('click') // any send reads again
    await flushPromises()
    s.onPut = (p) => {
      if (p.op === 'clear_jobs') s.data.jobs = s.data.jobs.filter((j) => j.state === 'running')
    }
    await w.find('[data-jobs-clear]').trigger('click')
    await flushPromises()
    expect(s.putsOf('clear_jobs')).toEqual([{ op: 'clear_jobs' }])
    expect(w.findAll('[data-job]')).toHaveLength(1)
    expect(w.find('[data-jobs-clear]').exists()).toBe(false)
  })

  it('shows the downloads right under the presets, where a download is started', async () => {
    const { w } = await mountAdmin({ entries: [video(1)] })
    const titles = w.findAll('[data-slot="card-title"]').map((c) => c.text())
    expect(titles.slice(0, 2)).toEqual([CATALOG.entries_title, CATALOG.jobs_title])
  })

  // ---- polling --------------------------------------------------------------

  it('polls while work runs and stops when nothing does', async () => {
    vi.useFakeTimers()
    const { s } = await mountAdmin({ probe: { running: true, results: [] }, targets: ['nas'] })
    const afterLoad = s.gets()
    await vi.advanceTimersByTimeAsync(3100)
    expect(s.gets()).toBeGreaterThanOrEqual(afterLoad + 3)

    s.data.probe = { running: false, results: [] }
    await vi.advanceTimersByTimeAsync(1100)
    const settled = s.gets()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(s.gets(), 'nothing runs any more: no request').toBe(settled)
  })

  it('does not poll a page where nothing ever ran', async () => {
    vi.useFakeTimers()
    const { s } = await mountAdmin({ targets: ['nas'] })
    // The one look at the shares asked on mount is followed by one read.
    await vi.advanceTimersByTimeAsync(1500)
    const settled = s.gets()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(s.gets()).toBe(settled)
  })

  it('keeps reading after a failed read while work runs', async () => {
    vi.useFakeTimers()
    const { s } = await mountAdmin({ probe: { running: true, results: [] }, targets: ['nas'] })
    const ok = s.spy.getMockImplementation()!
    s.spy.mockImplementationOnce(async () => {
      throw new Error('plugin restarting')
    })
    await vi.advanceTimersByTimeAsync(1100)
    s.spy.mockImplementation(ok)
    const afterFailure = s.gets()
    await vi.advanceTimersByTimeAsync(3100)
    expect(s.gets(), 'the page tried again').toBeGreaterThan(afterFailure)
    s.data.probe = { running: false, results: [] }
    await vi.advanceTimersByTimeAsync(1100)
    const settled = s.gets()
    await vi.advanceTimersByTimeAsync(5000)
    expect(s.gets()).toBe(settled)
  })

  it('stops saying a read failed once one succeeds, while work runs', async () => {
    // Seen on a phone during a download: its screen goes off, the read in
    // progress is cut, and "Failed to fetch" stayed under a healthy download.
    vi.useFakeTimers()
    const { w, s } = await mountAdmin({ probe: { running: true, results: [] }, targets: ['nas'] })
    s.spy.mockImplementationOnce(async () => {
      throw new TypeError('Failed to fetch')
    })
    await vi.advanceTimersByTimeAsync(1100)
    expect(w.find('[data-read-error]').text()).toBe('Error: Failed to fetch')
    await vi.advanceTimersByTimeAsync(1100)
    expect(w.find('[data-read-error]').exists()).toBe(false)
  })

  it('comes back by itself after a first load that failed', async () => {
    vi.useFakeTimers()
    const s = server({ entries: [video(1)], targets: ['nas'] })
    s.spy.mockImplementationOnce(async () => {
      throw new TypeError('Failed to fetch')
    })
    const w = mountPage()
    await flushPromises()
    expect(w.find('[data-add-links]').attributes('disabled')).toBeDefined()
    await vi.advanceTimersByTimeAsync(5100)
    expect(w.find('[data-read-error]').exists()).toBe(false)
    expect(w.find('[data-add-links]').attributes('disabled')).toBeUndefined()
  })

  // ---- the shares are not known for good ------------------------------------

  it('asks the plugin to look at its shares on mount, and again when the dialog opens', async () => {
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: ['nas'] })
    expect(s.putsOf('list_targets')).toHaveLength(1)
    await w.find('[data-entry-select]').setValue(true)
    await w.find('[data-download]').trigger('click')
    await flushPromises()
    expect(s.putsOf('list_targets')).toHaveLength(2)
  })

  it('asks again for the shares every ten seconds while none is offered, and stops once one is', async () => {
    vi.useFakeTimers()
    const { s } = await mountAdmin({ targets: [] })
    expect(s.putsOf('list_targets')).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(10_100)
    expect(s.putsOf('list_targets'), 'the page sits idle and asks again').toHaveLength(2)

    s.data.targets = ['nas']
    await vi.advanceTimersByTimeAsync(10_100)
    expect(s.putsOf('list_targets'), 'a share is there: no more asking').toHaveLength(2)
    await vi.advanceTimersByTimeAsync(30_000)
    expect(s.putsOf('list_targets')).toHaveLength(2)
  })

  it('offers Download once a share shows up after the page loaded', async () => {
    vi.useFakeTimers()
    const { w, s } = await mountAdmin({ entries: [video(1)], targets: [] })
    await w.find('[data-entry-select]').setValue(true)
    expect(w.find('[data-download]').attributes('disabled')).toBeDefined()
    s.data.targets = ['nas']
    await vi.advanceTimersByTimeAsync(1100)
    expect(w.find('[data-download]').attributes('disabled')).toBeUndefined()
    expect(w.text()).not.toContain(CATALOG.no_writable_share)
  })

  it('starts polling when a probe is sent', async () => {
    vi.useFakeTimers()
    const { w, s } = await mountAdmin()
    s.onPut = (p) => {
      if (p.op === 'probe') s.data.probe = { running: true, results: [{ id: 1, line: VIDEO_URL, state: 'pending' }] }
    }
    await w.find('[data-add-links]').trigger('click')
    await flushPromises()
    await typeDialog('[data-links]', VIDEO_URL)
    await clickDialog('[data-add-submit]')
    expect(w.text()).toContain(CATALOG.line_waiting)
    const before = s.gets()
    await vi.advanceTimersByTimeAsync(2100)
    expect(s.gets()).toBeGreaterThan(before)
  })

  // ---- yt-dlp ---------------------------------------------------------------

  it('shows the version and the channel, and switches to nightly', async () => {
    const { w, s } = await mountAdmin()
    expect(w.find('[data-tool-version]').text()).toContain('2026.10.26')
    const box = w.find('[data-nightly]')
    expect((box.element as HTMLInputElement).checked).toBe(false)
    await box.setValue(true)
    expect(s.putsOf('set_channel')).toEqual([{ op: 'set_channel', channel: 'nightly' }])
  })

  it('checks for an update with the guard on, and offers "install anyway" only after a refusal', async () => {
    const { w, s } = await mountAdmin()
    expect(w.find('[data-install-anyway]').exists()).toBe(false)
    await w.find('[data-update]').trigger('click')
    expect(s.putsOf('update_tool')).toEqual([{ op: 'update_tool', force: false }])
  })

  it('says the refusal and installs anyway on request', async () => {
    const { w, s } = await mountAdmin({
      tool: {
        ...state().tool,
        error_code: { code: 'rollback_older', params: { offered: '2025.12.31', installed: '2026.10.26' } },
        forceable: true,
      },
    })
    expect(w.find('[data-tool-error]').text()).toContain('release 2025.12.31 is older than the installed 2026.10.26')
    await w.find('[data-install-anyway]').trigger('click')
    expect(s.putsOf('update_tool')).toEqual([{ op: 'update_tool', force: true }])
  })

  it('shows a failure that no forced update would take without the button', async () => {
    const { w } = await mountAdmin({
      tool: { ...state().tool, error_code: { code: 'refused_bad_signature', params: { detail: 'x' } }, forceable: false },
    })
    expect(w.find('[data-tool-error]').text()).toContain('not signed by yt-dlp')
    expect(w.find('[data-install-anyway]').exists()).toBe(false)
  })

  it('greys the update out while it runs, and says what it waits for', async () => {
    const { w } = await mountAdmin({
      tool: { ...state().tool, updating: true, waiting_for_jobs: true },
    })
    expect(w.find('[data-update]').attributes('disabled')).toBeDefined()
    expect(w.text()).toContain(CATALOG.waiting_for_jobs)
  })

  it('says why the last update failed in the page\'s language, with the raw text behind it', async () => {
    const { w } = await mountAdmin({
      tool: {
        ...state().tool,
        error_code: { code: 'install_swap', params: { detail: 'Permission denied (os error 13)' } },
      },
    })
    expect(w.find('[data-tool-error]').text()).toContain(
      'The last update failed: the new yt-dlp could not be put in place: Permission denied (os error 13)',
    )
  })

  it('says why the plugin\'s own JavaScript runtime could not be installed', async () => {
    const { w } = await mountAdmin({
      tool: { ...state().tool, runtime_error_code: { code: 'fetch', params: { detail: 'connection reset' } } },
    })
    expect(w.find('[data-runtime-error]').text()).toContain('JavaScript runtime: the download failed: connection reset')
  })

  it('says a share error is the share\'s, not yt-dlp\'s', async () => {
    const job: Job = {
      id: 1, presets: [1], target: { root: 'nas', path: '' }, state: 'done',
      rows: [
        { preset: 1, id: 'a', title: 'A', state: 'failed', detail: { code: 'io', detail: 'Permission denied (os error 13)' } },
        { preset: 1, id: 'b', title: 'B', state: 'failed', detail: { code: 'failed_silent' } },
      ],
    }
    const { w } = await mountAdmin({ jobs: [job] })
    const rows = w.findAll('[data-job-row]').map((r) => r.text())
    expect(rows[0]).toContain('the share answered: Permission denied (os error 13)')
    expect(rows[0]).not.toContain('yt-dlp:')
    expect(rows[1]).toContain('yt-dlp stopped without saying why')
  })

  it('says the last playback that failed, why, where and when, with yt-dlp\'s own words', async () => {
    const quiet = await mountAdmin()
    expect(quiet.w.find('[data-last-failure]').exists()).toBe(false)
    cleanup()
    const time = 1_730_000_000
    const { w } = await mountAdmin({
      last_failure: { time, host: 'www.youtube.com', code: 'guard_refused', detail: 'ERROR: local network refused: 10.0.0.1' },
    })
    const text = w.find('[data-last-failure]').text()
    expect(text).toContain(CATALOG.play_failed_guard_refused)
    expect(text).toContain('www.youtube.com')
    expect(text).toContain(new Date(time * 1000).toLocaleString())
    expect(w.find('[data-last-failure-detail]').text()).toContain('yt-dlp said: ERROR: local network refused: 10.0.0.1')
  })

  it('clears the last playback failure on request', async () => {
    const { w, s } = await mountAdmin({
      last_failure: { time: 1_730_000_000, host: 'www.youtube.com', code: 'no_formats', detail: '' },
    })
    const button = w.get('[data-clear-failure]')
    expect(button.text()).toBe(CATALOG.btn_clear_failure)
    await button.trigger('click')
    await flushPromises()
    expect(s.putsOf('clear_failure')).toEqual([{ op: 'clear_failure' }])
  })

  it('says when a check found nothing new, and not while one runs or after a failure', async () => {
    const time = 1_730_000_000
    const checked = await mountAdmin({ tool: { ...state().tool, last_check: time } })
    expect(checked.w.find('[data-checked]').text()).toContain(`Up to date (checked ${new Date(time * 1000).toLocaleString()})`)
    cleanup()
    const running = await mountAdmin({ tool: { ...state().tool, last_check: time, updating: true } })
    expect(running.w.find('[data-checked]').exists()).toBe(false)
    cleanup()
    const failed = await mountAdmin({
      tool: { ...state().tool, last_check: time, error_code: { code: 'refused_not_listed' } },
    })
    expect(failed.w.find('[data-checked]').exists()).toBe(false)
    cleanup()
    const never = await mountAdmin()
    expect(never.w.find('[data-checked]').exists()).toBe(false)
  })

  it('keeps reading while the first install is pending, and shows it once done', async () => {
    vi.useFakeTimers()
    const { w, s } = await mountAdmin({ tool: { ...state().tool, installed: false, version: null }, targets: ['nas'] })
    expect(w.find('[data-tool-version]').text()).toContain(CATALOG.tool_not_installed)
    // The install starts and ends between two reads.
    s.data.tool = { ...state().tool }
    await vi.advanceTimersByTimeAsync(1100)
    expect(w.find('[data-tool-version]').text()).toContain('2026.10.26')
    // Let the mount's own grace reads run out first: the page asks for the
    // shares (`list_targets`) right after its first read, and that request's
    // few follow-up reads may land after the install is shown — on CI they
    // did, and counting from here read one too many (6 for 5). Five seconds
    // cover the longest grace (3 reads, one a second); the page still
    // reading past that, because work seems to run, is what fails below.
    await vi.advanceTimersByTimeAsync(5_000)
    const settled = s.gets()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(s.gets(), 'installed: no more reading').toBe(settled)
  })

  it('names a download row by its title, "track n" for a nameless track, and the number of a gone preset', async () => {
    const job: Job = {
      id: 1, presets: [3, 2], target: { root: 'nas', path: '' }, state: 'done',
      rows: [
        { preset: 3, id: '', title: '', state: 'failed', detail: { code: 'no_such_preset' } },
        { preset: 2, id: 'a', title: 'First', state: 'done' },
        { preset: 2, id: 'b', title: '', state: 'done' },
      ],
    }
    const { w } = await mountAdmin({ jobs: [job] })
    const titles = w.findAll('[data-job-row-title]').map((r) => r.text())
    // "track 2": its place in its own preset, not in the job.
    expect(titles).toEqual(['Preset 3', 'First', 'track 2'])
  })

  it('says yt-dlp is not installed yet', async () => {
    const { w } = await mountAdmin({
      tool: { ...state().tool, installed: false, version: null },
    })
    expect(w.find('[data-tool-version]').text()).toContain(CATALOG.tool_not_installed)
  })

  // ---- the device -----------------------------------------------------------

  it('tells a missing python3 with the exact command, and asks again on request', async () => {
    const { w, s } = await mountAdmin({
      capabilities: {
        python3: null, js_runtime: null, js_runtime_slow: false,
        apt_hint: 'sudo apt install python3', checking: false, js_hopeless: false, js_runtime_unmaintained: false,
        ffmpeg: null, ffmpeg_hint: 'sudo apt install ffmpeg',
      },
    })
    expect(w.find('[data-python]').text()).toContain('sudo apt install python3')
    // No apt hint for the JavaScript runtime.
    expect(w.find('[data-js]').text()).not.toContain('apt')
    // ffmpeg is optional, and says what its absence costs and how to fix it.
    expect(w.find('[data-ffmpeg]').text()).toBe(
      "ffmpeg is missing: downloads stay in the site's format. Install it with: sudo apt install ffmpeg",
    )
    await w.find('[data-recheck]').trigger('click')
    expect(s.putsOf('reprobe')).toHaveLength(1)
  })

  it('names the ffmpeg found', async () => {
    const { w } = await mountAdmin()
    expect(w.find('[data-ffmpeg]').text()).toBe('ffmpeg 7.1.1-1+b1: downloads can be converted to mp3 or m4a')
  })

  // The whole sentence, with toBe: the two parts were once printed glued
  // together ("…: quickjsQuickJS is…"), which a `toContain` let through. And
  // it says the runtime is only the second attempt's, which is what the
  // wrapper does: a device showing QuickJS still plays without it first.
  it('names the fallback runtime, says QuickJS is slow, and that none helps where none exists', async () => {
    const base = state().capabilities
    const slow = await mountAdmin({ capabilities: { ...base, js_runtime: 'quickjs', js_runtime_slow: true } })
    expect(slow.w.find('[data-js]').text()).toBe(
      'JavaScript runtime, used only when a video fails without one: QuickJS It is slow: about two minutes for such a video.',
    )
    cleanup()
    const none = await mountAdmin({ capabilities: { ...base, js_runtime: null, js_hopeless: true } })
    expect(none.w.find('[data-js]').text()).toBe(CATALOG.js_hopeless)
    cleanup()
    const fine = await mountAdmin()
    expect(fine.w.find('[data-js]').text()).toBe('JavaScript runtime, used only when a video fails without one: Node.js')
  })

  // Past node 22's end of life the runtime line stays, and one sentence says
  // the plugin keeps the last node 22 as it is.
  it('says the plugin\'s own node 22 is no longer maintained, only when the plugin says so', async () => {
    const base = state().capabilities
    const old = await mountAdmin({ capabilities: { ...base, js_runtime_unmaintained: true } })
    expect(old.w.find('[data-js]').text()).toBe(
      'JavaScript runtime, used only when a video fails without one: Node.js '
        + 'Node.js 22 is no longer maintained by its authors: the plugin keeps its last release as it is.',
    )
    cleanup()
    const fine = await mountAdmin()
    expect(fine.w.find('[data-js]').text()).not.toContain(CATALOG.js_unmaintained)
  })

  it('names the runtime a failure is about', async () => {
    const { w } = await mountAdmin({
      tool: {
        ...state().tool,
        runtime_error_code: { code: 'bad_signature', params: { runtime: 'node', detail: 'made by none of the embedded release keys' } },
      },
    })
    expect(w.find('[data-runtime-error]').text()).toBe(
      'JavaScript runtime: the published sums are not signed by a known Node.js release key: made by none of the embedded release keys',
    )
  })

  // ---- loading --------------------------------------------------------------

  it('an entry takes two lines on a phone, the title alone on the second', async () => {
    const { w } = await mountAdmin({ entries: [video(1)] })
    const row = w.find('[data-entry-row]')
    expect(row.classes()).toContain('max-md:flex')
    expect(row.classes()).toContain('max-md:flex-wrap')
    const cell = w.find('[data-entry-title]').element.closest('td')!
    expect(cell.classList.contains('max-md:order-3'), cell.outerHTML).toBe(true)
    expect(cell.classList.contains('max-md:basis-full'), cell.outerHTML).toBe(true)
    expect(w.find('thead').classes()).toContain('max-md:hidden')
  })

  it('a probed description or a job\'s detail wraps instead of widening the row', async () => {
    const found = { url: OTHER_URL, kind: 'video' as const, title: 'Me at the zoo', channel: 'jawed', count: null, site: 'Youtube', identity: null, present: false }
    const job: Job = {
      id: 7,
      presets: [1],
      target: { root: 'nas', path: '' },
      state: 'running',
      rows: [
        { preset: 1, id: 'b', title: 'Broken', state: 'failed', detail: { code: 'failed', detail: 'ERROR: Video unavailable' }, notes: [{ code: 'no_ffmpeg' }] },
      ],
    }
    const { w } = await mountAdmin({
      entries: [video(1)],
      probe: { running: false, results: [{ id: 1, line: OTHER_URL, state: 'found', choices: [found, { ...found, url: LIST_URL, kind: 'playlist' }] }] },
      jobs: [job],
    })
    const description = w.find('[data-add-choice]').element.previousElementSibling!
    expect(description.classList.contains('min-w-0'), description.outerHTML).toBe(true)
    expect(description.classList.contains('wrap-anywhere'), description.outerHTML).toBe(true)
    const note = w.find('[data-job-row-note]').element
    expect(note.classList.contains('wrap-anywhere'), note.outerHTML).toBe(true)
    const detail = [...w.find('[data-job-row]').element.querySelectorAll('span')].find((s) =>
      s.textContent!.includes('ERROR: Video unavailable'),
    )!
    expect(detail.classList.contains('min-w-0'), detail.outerHTML).toBe(true)
    expect(detail.classList.contains('wrap-anywhere'), detail.outerHTML).toBe(true)
  })

  it('is inert when the first load failed: nothing can overwrite what it could not read', async () => {
    const s = server()
    s.spy.mockImplementation(async () => new Response(JSON.stringify({ error: 'plugin_timeout' }), { status: 502 }))
    const w = mountPage()
    await flushPromises()
    expect(w.text()).toContain('Error: plugin_timeout')
    expect(w.find('[data-download]').attributes('disabled')).toBeDefined()
    expect(s.spy.mock.calls.filter((c) => (c[1] as RequestInit | undefined)?.method === 'PUT')).toHaveLength(0)
  })
})
