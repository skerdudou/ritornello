import { api, ReorderList, Select, SelectItem, toast } from '@ritornello/ui'
import { flushPromises, mount, type DOMWrapper, type VueWrapper } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import type { LanguagePackRow, LocalePayload } from '../types'
import { packRow } from '../testing/languagePacks'

// Same approach as `useTheme.test.ts`: we keep the real module (components,
// `api`, ...) and replace only the two `toast` entries this view uses, so we
// can observe them without showing any notification.
// `api.put` is wrapped (not replaced): the toggle must really go through the
// spied `fetch` below, while staying observable by the tests.
vi.mock('@ritornello/ui', async () => {
  const actual = await vi.importActual<typeof import('@ritornello/ui')>('@ritornello/ui')
  return {
    ...actual,
    api: { ...actual.api, put: vi.fn(actual.api.put) },
    toast: { ...actual.toast, error: vi.fn(), success: vi.fn() },
  }
})

const CATALOGUE = {
  config_title: 'Configuration',
  plugins_title: 'Plugins',
  col_plugin: 'Plugin', col_kind: 'Genre', col_state: 'État', col_enabled: 'Actif',
  col_version: 'Version', col_actions: 'Actions',
  connected: 'connecté', unavailable: 'unavailable', stalled: 'figé', disabled: 'désactivé',
  starting: 'démarrage', busy: 'occupé',
  plugin_incompatible_legacy: 'Construit pour un protocole ancien ({found}) ; mettez à jour ce greffon',
  plugin_incompatible_missing: 'Annonce sa partie « {contract} » sans la version de ce contrat',
  plugin_incompatible_unexpected: "Annonce le contrat « {contract} », qu'il ne sert pas",
  plugin_incompatible_major: 'Contrat « {contract} » incompatible : construit pour {found}, ce cœur parle {expected}',
  plugin_limited: 'Limité — contrat « {contract} » {found}, ce cœur parle {expected} : certaines fonctions de ce greffon sont inactives ; mettez à jour le cœur',
  admin_link: 'admin', toggle_plugin: 'Activer ou désactiver {name}',
  plugin_enabled: '{name} activé.', plugin_disabled: '{name} désactivé.',
  update_binary_missing: 'Non installé', update_undeclared: 'Installé mais non déclaré',
  update_removal_pending: 'Effacement du binaire…',
  plugin_move_up: 'Monter', plugin_move_down: 'Descendre',
  plugin_install: 'Installer', plugin_declare: 'Déclarer',
  plugin_remove_binary: 'Supprimer le binaire', plugin_uninstall: 'Désinstaller',
  plugin_privileged_note: 'Composant privilégié : installez-le ou désinstallez-le avec ritornello-install.',
  plugin_uninstall_confirm: 'Désinstaller {name} ? Sa configuration est conservée, une réinstallation la retrouve.',
  plugin_remove_binary_confirm: 'Supprimer le binaire « {file} » ? Cette action est irréversible.',
  plugin_order_note: "L'ordre commande la clé de source et la priorité des métadonnées.",
  audio_output: 'Sortie audio', audio_default_device: 'Par défaut (système)',
  eq_title: 'Égaliseur',
  language: 'Langue', save: 'Enregistrer', ok: 'OK',
  display_card_title: 'Langue et affichage', player_card_title: 'Lecteur',
  recent_errors: 'Dernières erreurs',
  startup_title: 'Démarrage', startup_on: 'allumé', startup_standby: 'veille',
  clock_date_label: 'Date', clock_hours_label: 'Heures',
  clock_24h: '24 h (13:05)', clock_12h: '12 h (1:05 PM)',
  clock_date_dmy: '31/12/2026', clock_date_ymd: '2026-12-31', clock_date_mdy: '12/31/2026',
  clock_hint: "Sert à l'horloge de veille des afficheurs.",
  startup_previous: 'état précédent',
  volume_hold_initial: 'Délai initial (ms)', volume_hold_interval: 'Intervalle de répétition (ms)',
  volume_hold_hint: 'Quand une touche de volume reste enfoncée : le délai avant que le volume se remette à bouger, puis la cadence à laquelle il avance.',
  overlay_ms_label: "Durée d'affichage (volume, messages) (ms)",
  tens_window_ms_label: 'Fenêtre de saisie du cumul +10 (ms)',
  seek_step_label: 'Pas de déplacement (s)',
  cover_card_title: "Pochettes d'album",
  cover_cache_budget_label: 'Budget mémoire (Mio)',
  cover_cache_budget_help: 'Borne les octets réseau et les vignettes gardées.',
  cover_cache_estimate:
    'Avec {budget} Mio de budget, un plafond de {download} Mio et des entrées d\'au plus {entry} Kio : au moins {floor} pochettes, environ {typical} pour une bibliothèque locale.',
  cover_cache_estimate_unlimited: 'Au moins {floor} pochettes ; le cache en garde quelques centaines au plus.',
  cover_predicted_weight: 'une vignette pèse environ {kio} Kio',
  cover_download_max_label: 'Plafond de téléchargement automatique (Mio)',
  cover_download_max_help: 'Plus grande pochette téléchargée automatiquement depuis internet.',
  cover_source_max_label: 'Plafond de la source (Mio)',
  cover_source_max_help: 'Toujours appliqué.',
  cover_rendition_label: 'Réencoder les pochettes',
  cover_rendition_help: 'Décoché, la source part telle quelle.',
  cover_max_edge_label: 'Côté le plus long (px)',
  cover_jpeg_quality_label: 'Qualité JPEG',
  cover_jpeg_quality_help: 'JPEG seulement.',
  cover_passthrough_max_label: 'Ne pas réencoder en dessous de (Kio)',
  cover_passthrough_max_help: 'Un seuil.',
  cover_max_pixels_label: 'Plafond de décodage (Mpx)',
  cover_max_pixels_help: 'Lu dans l’en-tête.',
  toc_label: 'sections',
  alarms_title: 'Réveils',
  update_title: 'Mises à jour',
  update_check: 'Vérifier',
  update_install: 'Installer',
  update_no_release: 'Aucune version publiée',
  update_never_checked: 'Jamais vérifié',
  update_aligned: 'À jour',
  update_aligned_release: 'À jour : version {version}',
  update_core_unchanged: '(inchangé dans la {release})',
  update_unknown: 'Inconnu',
  update_rolled_back: 'Retour en arrière effectué',
  update_partial_failure_note: 'Seule la première cause est montrée',
  update_release_notes: 'Notes de version',
  update_policy_label: 'Vérifications automatiques',
  update_policy_off: 'Désactivées',
  update_policy_check: 'Vérifier seulement',
  update_policy_check_and_install: 'Vérifier et installer',
  update_hour_label: 'Heure',
  update_cadence_label: 'Cadence',
  update_cadence_daily: 'Quotidienne',
  update_cadence_weekly: 'Hebdomadaire',
  update_cadence_day_label: 'Jour',
  update_prereleases_label: 'Proposer les versions beta',
  update_prereleases_help: 'Y compris quand vous vérifiez à la main.',
  // m5: the plugin table's "Genre" column now runs the same wire kinds
  // through this vocabulary, like the installables dialog already did.
  plugin_kind_source: 'source',
  plugin_kind_display: 'affichage',
  plugin_kind_input: 'entrée',
  plugin_kind_metadata: 'métadonnées',
  plugin_kind_admin: 'administration',
  language_pack_install: 'Installer',
  language_pack_update: 'Mettre à jour',
  language_pack_remove: 'Retirer',
  language_pack_update_available: 'Un greffon plus récent est disponible',
  language_pack_installing: 'Installation de {language}…',
  language_pack_removing: 'Retrait de {language}…',
  language_pack_official: 'Ritornello (greffon officiel)',
  language_pack_from: 'Depuis {source}',
  language_pack_not_installed: 'Non installé',
  language_pack_overlap_intro: 'Plusieurs greffons couvrent le même module.',
  language_pack_overlap_module: 'Module {module}',
  language_pack_overlap_choose: 'Greffon qui parle pour {module}',
  language_pack_remove_confirm_several: 'Retirer tous les greffons de la langue {language} : {packs} ?',
  languages_add_title: 'Ajouter une langue',
  languages_add_description: 'Langues que cette version publie.',
  languages_add_empty: 'Rien à ajouter.',
  installables_title: 'Ajouter un greffon',
  installables_checking: 'Recherche des composants…',
  installables_retry: 'Réessayer',
  installables_install: 'Installer',
  installables_confirm_third_party_title: 'Installer un greffon tiers',
  installables_confirm_third_party: "{component} vient de {repo}, un dépôt qui n'est pas celui de Ritornello.",
  language_pack_remove_confirm:
    "Retirer le greffon {language} ? L'interface repasse en anglais si c'est la langue utilisée.",
}

/** Payloads served by the fake `fetch`, overridable per test. */
function payloads() {
  return {
    '/api/status': {
      plugins: [
        { name: 'radio', kind: 'source', connected: true, admin: true },
        { name: 'cd', kind: 'source', connected: false, admin: false },
      ],
      active_source: 'radio',
    } as unknown,
    '/api/audio-output': {
      devices: [
        { name: 'hw:CARD=Headphones', description: 'bcm2835 Headphones — Direct hardware device' },
        { name: 'hw:CARD=HDMI', description: '' },
      ],
      current: 'hw:CARD=HDMI',
    } as unknown,
    '/api/locale': {
      locales: ['en', 'fr'],
      current: 'fr',
      // Both complete: existing tests in this file assume the language card
      // shows nothing but the plain selector (task 14 predates none of
      // them, and the owner's rule is "nothing for a complete language").
      completeness: [
        { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
        { language: 'fr', complete: true, done: 1, total: 1, complete_modules: ['core'] },
      ],
      fallback_current: 'en',
      fallback_candidates: ['en'],
      packs: [],
      // `as LocalePayload`, not `as unknown`: fix round 2, "a deferred minor
      // promoted" of the whole-branch review. `as unknown` hid this fixture
      // from `npm run typecheck` entirely, so a newly required field on
      // `LocalePayload` would compile here and crash at runtime — exactly
      // what happened once already during this delivery. Widening to the
      // real interface (rather than `satisfies`, which would have kept
      // `complete` narrowed to the literal `true` this fixture happens to
      // write, and then refused every override in this file that legitimately
      // sets it `false`) is what every `/api/locale` override below is
      // actually checked against, through `Partial<Payloads>`.
    } as LocalePayload,
    '/api/logs': { lines: ['WARN plugin radio unavailable'] } as unknown,
    '/api/settings': {
      volume_repeat_initial_ms: 1000, volume_repeat_interval_ms: 500, startup_power: 'on',
      overlay_ms: 5000, tens_window_ms: 5000, seek_step_s: 10,
      cover_cache_budget_mio: 50, cover_download_max_mio: 2,
      cover_source_max_mio: 20, cover_rendition: true, cover_max_edge_px: 640,
      cover_jpeg_quality: 85, cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16,
      update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
      update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
    } as unknown,
    '/api/update': {
      outcome: { kind: 'never_checked' },
      release_version: null,
      release_url: null,
      last_check_unix_s: null,
      components: [],
      busy: null,
      last_rollback: null,
    } as unknown,
    '/api/i18n': CATALOGUE as unknown,
  }
}

type Payloads = ReturnType<typeof payloads>

/** `/api/locale` fixture for the language-pack gesture tests: same base
 * shape `payloads()` itself uses (both languages complete, so
 * `LanguageCard`'s own fallback control stays out of the way), `packs`
 * overridden per call. Module-scoped so both the gesture tests and the
 * polling tests below can build on it. */
function localeWithPacks(
  packs: LanguagePackRow[],
): LocalePayload {
  return {
    locales: ['en', 'fr'],
    current: 'fr',
    completeness: [
      { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
      { language: 'fr', complete: true, done: 1, total: 1, complete_modules: ['core'] },
    ],
    fallback_current: 'en',
    fallback_candidates: ['en'],
    packs,
  }
}

/**
 * A check that landed a minute ago: the two add-dialogs then open without
 * running one of their own (`useUpdateCheck`), which is what the gesture tests
 * below are about. The dialogs' own check is covered where it is the subject.
 */
function freshUpdate(): unknown {
  return {
    outcome: { kind: 'ok' },
    release_version: '1.0.0',
    release_url: null,
    last_check_unix_s: Math.floor(Date.now() / 1000) - 60,
    components: [],
    busy: null,
    last_rollback: null,
  }
}

/** The dialog's content is teleported, so it is found from the body. */
function inDialog<T extends HTMLElement = HTMLElement>(selector: string): T | null {
  return document.body.querySelector<T>(selector)
}

/** Opens "Add a language" from the language card. */
async function openAddLanguage(w: VueWrapper) {
  await w.find('[data-add-language-open]').trigger('click')
  await flushPromises()
}

// jsdom does not implement IntersectionObserver: the view needs it for the
// scrollspy, so we replace it with a fake class that captures the callback,
// letting the tests simulate sections entering/leaving the viewport.
type IOCallback = (entries: Array<{ target: Element; isIntersecting: boolean }>) => void
let ioCallback: IOCallback | null = null
class FakeIO {
  constructor(cb: IOCallback) { ioCallback = cb }
  observe() {}
  disconnect() {}
}

/**
 * Mounts ConfigView with an in-memory router (RouterLink is imported directly
 * by the SFC: it needs a real router, which additionally lets us observe the
 * `href` actually resolved) and a spied `fetch`.
 */
async function mountView(
  overrides: Partial<Payloads> = {},
  putError?: string,
  postError?: string,
  deleteError?: string,
) {
  const table = { ...payloads(), ...overrides }
  const puts: Array<{ url: string; body: unknown }> = []
  // `api.post`'s body is `JSON.stringify(undefined)`, which **is** `undefined`
  // (not the string `"undefined"`) — the check gesture's own shape (Ruling
  // 43), so `undefined` is recorded as such rather than forced through
  // `JSON.parse`, which would throw on it.
  const posts: Array<{ url: string; body: unknown }> = []
  // `api.del` carries no body at all (Step 1): only the URL is worth
  // recording.
  const deletes: Array<{ url: string }> = []
  const spy = vi.fn(async (url: string, init?: RequestInit) => {
    if (init?.method === 'PUT') {
      puts.push({ url, body: JSON.parse(String(init.body)) })
      if (putError) {
        return new Response(JSON.stringify({ error: putError }), { status: 422 })
      }
      return new Response(null, { status: 204 })
    }
    if (init?.method === 'POST') {
      posts.push({ url, body: init.body === undefined ? undefined : JSON.parse(String(init.body)) })
      if (postError) {
        return new Response(JSON.stringify({ error: postError }), { status: 422 })
      }
      // The real route answers 202 on enqueue only: `busy` is set later, by
      // the worker task (see the polling tests below).
      return new Response(null, { status: 202 })
    }
    if (init?.method === 'DELETE') {
      deletes.push({ url })
      if (deleteError) {
        return new Response(JSON.stringify({ error: deleteError }), { status: 404 })
      }
      return new Response(null, { status: 204 })
    }
    const data = (table as Record<string, unknown>)[url]
    if (data === undefined) return new Response('unknown', { status: 404 })
    return new Response(JSON.stringify(data), { status: 200 })
  })
  vi.stubGlobal('fetch', spy)
  vi.stubGlobal('IntersectionObserver', FakeIO)

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/config', component: { template: '<div />' } },
      { path: '/plugins/:name/', component: { template: '<div />' } },
    ],
  })
  router.push('/config')
  await router.isReady()

  const ConfigView = (await import('./ConfigView.vue')).default
  // Attached to the real document (not to a detached node, `mount`'s default):
  // the table of contents finds its sections through `document.getElementById`,
  // which sees nothing outside the document tree. We start from an empty body
  // on every mount so that the section ids (unique per payload, but reused
  // between tests) do not point at the previous mount.
  document.body.innerHTML = ''
  const w = mount(ConfigView, { global: { plugins: [router] }, attachTo: document.body })
  await flushPromises()
  return { w, spy, puts, posts, deletes, table }
}

/**
 * Sugar for the toggle tests: they only override `/api/status`, unlike
 * `mountView` which expects one payload per URL. Reuses the same mount rather
 * than inventing a second one.
 */
async function mountWithStatus(status: unknown) {
  const { w } = await mountView({ '/api/status': status })
  return w
}

/** The kind names a row's icons carry as `title`, in order. */
function kindTitles(row: { findAll: (s: string) => Array<{ attributes: (n: string) => string | undefined }> }) {
  return row.findAll('[data-kind-icon]').map((i) => i.attributes('title'))
}

function resetMocks() {
  vi.unstubAllGlobals()
  vi.mocked(toast.error).mockClear()
  vi.mocked(toast.success).mockClear()
  vi.mocked(api.put).mockClear()
}

// The largest surface migrated in this project had no unit test at all: four
// Rust tests covered the old server-rendered page and were deleted along with
// it (IMPORTANT 7 of the final review). Nothing exercised the columns of the
// plugin table any more, the connected/unavailable labels, the shape of the
// admin link URL, the audio PUT, the language PUT followed by the catalog
// reload, nor the rendering of the logs — and the empty audio output defect
// (IMPORTANT 3) is precisely the one such a test would have caught.
describe('ConfigView — plugin table', () => {
  beforeEach(resetMocks)

  it('renders one row per plugin with its six columns', async () => {
    const { w } = await mountView()
    const rows = w.findAll('[data-plugin-row]')
    expect(rows).toHaveLength(2)
    expect(rows[0]!.find('[data-plugin-name]').text()).toBe('radio')
    expect(kindTitles(rows[0]!)).toEqual(['source'])
    expect(rows[1]!.find('[data-plugin-name]').text()).toBe('cd')
    expect(kindTitles(rows[1]!)).toEqual(['source'])
    // Six headers, translated from the core catalog. The admin link and the
    // order arrows used to have a column each; they now sit in the plugin's
    // own cell, so that the card fits a phone. A header coming back here is
    // the card growing wider again.
    const headers = w.findAll('th').map((h) => h.text())
    expect(headers).toEqual(['Plugin', 'Genre', 'Version', 'État', 'Actif', 'Actions'])
    // And every row has exactly as many cells as there are headers.
    for (const r of rows) expect(r.findAll('td')).toHaveLength(6)
  })

  // The kind is an icon, named by its translated word twice over: as the
  // native `title` (the sighted reader's hover) and as screen-reader text (the
  // icon itself is `aria-hidden`). Both halves: four different kinds render
  // four different icons — a table that drew one glyph for everything would
  // pass a title-only assertion — and each carries its own word.
  it('draws one icon per kind, titled and read out with the translated kind name', async () => {
    const w = await mountWithStatus({
      plugins: [
        { name: 'a', kind: 'source', connected: true, admin: false },
        { name: 'b', kind: 'display', connected: true, admin: false },
        { name: 'c', kind: 'input', connected: true, admin: false },
        { name: 'd', kind: 'metadata', connected: true, admin: false },
      ],
      active_source: '',
    })
    const cells = w.findAll('[data-plugin-kind]')
    const icon = (i: number) => cells[i]!.get('[data-kind-icon]')
    expect(cells.map((c) => c.get('[data-kind-icon]').attributes('title'))).toEqual([
      'source', 'affichage', 'entrée', 'métadonnées',
    ])
    expect(cells.map((c) => c.get('[data-kind-icon]').attributes('data-kind-icon-name'))).toEqual([
      'source', 'display', 'input', 'metadata',
    ])
    for (let i = 0; i < 4; i++) {
      // Screen-reader text, and the glyph itself hidden from them.
      expect(icon(i).get('.sr-only').text()).toBe(icon(i).attributes('title'))
      expect(icon(i).find('[aria-hidden="true"] svg').exists()).toBe(true)
    }
    // Four kinds, four drawings.
    const drawings = cells.map((c) => c.get('svg').html())
    expect(new Set(drawings).size).toBe(4)
  })

  it('draws no icon, only a dash, for a plugin whose kind is not known yet', async () => {
    const w = await mountWithStatus({
      plugins: [{ name: 'mpd', kind: 'unknown', connected: false, admin: false }],
      active_source: '',
    })
    expect(w.find('[data-kind-icon]').exists()).toBe(false)
    expect(w.get('[data-plugin-kind]').text()).toBe('—')
  })

  it('distinguishes the connected state from the unavailable state', async () => {
    const { w } = await mountView()
    const rows = w.findAll('[data-plugin-row]')
    expect(rows[0]!.find('[data-plugin-state]').text()).toBe('connecté')
    expect(rows[1]!.find('[data-plugin-state]').text()).toBe('unavailable')
  })

  it('distinguishes the stalled state (process alive, silent at the deadline) from the other two', async () => {
    // Three situations the core now distinguishes (see /api/status):
    // announced+wired, dead before announcing itself, and alive but silent at
    // the deadline (may still announce itself later, without a restart). The
    // UI must no longer confuse them.
    const { w } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'radio', kind: 'source', connected: true, admin: true },
          { name: 'cd', kind: 'source', connected: false, admin: false },
          { name: 'files', kind: 'source', connected: false, stalled: true, admin: false },
        ],
        active_source: 'radio',
      },
    })
    const rows = w.findAll('[data-plugin-row]')
    const texts = rows.map((l) => l.find('[data-plugin-state]').text())
    expect(texts).toEqual(['connecté', 'unavailable', 'figé'])
    // Three distinct labels...
    expect(new Set(texts).size).toBe(3)
    // ...carried by three distinct badge styles: a mere change of text on the
    // "destructive" color would leave a stalled plugin dressed like a dead
    // plugin.
    const classes = rows.map(
      (l) => l.find('[data-plugin-state] [data-slot="badge"]').classes().join(' '),
    )
    expect(new Set(classes).size).toBe(3)
  })

  it('a busy plugin (reachable, but its page does not answer) reads busy, not connected', async () => {
    // `busy` comes from a ping of the admin page that times out: the plugin is
    // alive, it is wired, but a long `set_data` (network share) holds its lock.
    // "connected" would be true and useless: it is precisely what says nothing.
    const { w } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'files', kind: 'source', connected: true, admin: true, busy: true },
          { name: 'radio', kind: 'source', connected: true, admin: true },
        ],
        active_source: 'radio',
      },
    })
    const rows = w.findAll('[data-plugin-row]')
    const texts = rows.map((l) => l.find('[data-plugin-state]').text())
    expect(texts).toEqual(['occupé', 'connecté'])
    const classes = rows.map(
      (l) => l.find('[data-plugin-state] [data-slot="badge"]').classes().join(' '),
    )
    expect(classes[0]!).not.toBe(classes[1]!)
  })

  it('renders the admin link only for admin plugins, at /plugins/<name>/', async () => {
    const { w } = await mountView()
    const rows = w.findAll('[data-plugin-row]')
    const link = rows[0]!.find('[data-admin-link]')
    expect(link.exists()).toBe(true)
    // It is in the plugin's own cell now, beside the name.
    expect(rows[0]!.findAll('td')[0]!.find('[data-admin-link]').exists()).toBe(true)
    // The canonical form with a trailing slash: it is the history URL, pinned
    // on the core side too (`serves_shell("/plugins/radio/")`) and now the only
    // one the router lets live.
    expect(link.attributes('href')).toBe('/plugins/radio/')
    // An icon, named by its title and by screen-reader text, not by a word.
    expect(link.attributes('title')).toBe('admin')
    expect(link.get('.sr-only').text()).toBe('admin')
    expect(link.find('[aria-hidden="true"] svg').exists()).toBe(true)
    // "cd" is not admin: no link at all.
    expect(rows[1]!.find('[data-admin-link]').exists()).toBe(false)
  })

  it('an empty plugin table does not break the rendering', async () => {
    const { w } = await mountView({ '/api/status': { plugins: [], active_source: '' } })
    expect(w.findAll('[data-plugin-row]')).toHaveLength(0)
    expect(w.text()).toContain('Plugins')
  })

  // The `not_installed` row shape used to grow a synthetic line in this same
  // table (`availableRows`). It now lives entirely behind
  // `InstallablesDialog.vue`: this test is what would turn red if that row
  // ever leaked back into the table it was removed from.
  it('keeps a not_installed component out of the table, and offers it through its own dialog', async () => {
    const { w, posts } = await mountView({
      '/api/update': {
        outcome: { kind: 'ok' },
        release_version: '1.0.0',
        release_url: null,
        last_check_unix_s: Math.floor(Date.now() / 1000),
        components: [
          {
            name: 'console', kind: 'plugin', declared: false, binary_present: false,
            installed: null, offered: '1.0.0', availability: 'not_installed',
          },
        ],
        busy: null,
        last_rollback: null,
      },
    })
    // Only the two declared plugins from `/api/status` (radio, cd) — the
    // release's own component never had a line here to begin with.
    expect(w.findAll('[data-plugin-name]').map((n) => n.text())).toEqual(['radio', 'cd'])

    await w.find('[data-installables-open]').trigger('click')
    await flushPromises()
    // Teleported (`DialogPortal`), same reason `UpdateDialog.test.ts` and the
    // uninstall confirmation above both query `document.body` directly.
    const row = document.body.querySelector('[data-installable-row]')
    expect(row?.getAttribute('data-name')).toBe('console')

    ;(document.body.querySelector('[data-installable-install]') as HTMLElement).click()
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/update/install', body: { components: ['console'] } })
  })

  // Spec §4.5, the second consent, driven from the event: the Install
  // button inside the dialog, inside the mounted page. A stranger's plugin
  // is installed only once the page has named its repository and the
  // operator confirmed; closing the confirmation sends nothing.
  // **[MUTATION]** emit `install` from the dialog for a third-party row (the
  // first click installs): red on "nothing sent yet". **[MUTATION]** drop
  // `repo` from the confirmation's parameters: red on the text.
  describe('installing a third-party plugin', () => {
    const strangerOffer = () => ({
      ...(freshUpdate() as object),
      components: [
        {
          name: 'zed', kind: 'third_party', declared: false, binary_present: false,
          installed: null, offered: '1.2.0', availability: 'not_installed', third_party_repo: 'z/zed',
        },
      ],
    })

    async function pressInstall(w: VueWrapper) {
      await w.find('[data-installables-open]').trigger('click')
      await flushPromises()
      ;(document.body.querySelector('[data-installable-row][data-name="zed"] [data-installable-install]') as HTMLElement)
        .click()
      await flushPromises()
    }

    it('asks for consent naming the repository, and installs only once given', async () => {
      const { w, posts } = await mountView({ '/api/update': strangerOffer() })
      await pressInstall(w)
      expect(posts.filter((p) => p.url === '/api/update/install')).toEqual([])
      const dialog = document.body.querySelector('[data-third-party-install-dialog]')
      expect(dialog?.textContent).toContain("zed vient de z/zed, un dépôt qui n'est pas celui de Ritornello.")
      // One dialog at a time: the list is closed behind the confirmation.
      expect(document.body.querySelector('[data-installables-dialog]')).toBeNull()

      ;(document.body.querySelector('[data-third-party-install-confirm]') as HTMLElement).click()
      await flushPromises()
      // B3: the repository the confirmation named travels with the request,
      // so the core installs from it and from nothing else.
      // **[MUTATION]** drop `target.repo` from `confirmThirdPartyInstall`: red.
      expect(posts.filter((p) => p.url === '/api/update/install'))
        .toEqual([{ url: '/api/update/install', body: { components: ['zed'], from: { zed: 'z/zed' } } }])
      expect(document.body.querySelector('[data-third-party-install-dialog]')).toBeNull()
      expect(document.body.querySelector('[data-installables-dialog]')).not.toBeNull()
    })

    // Fix round 1: a job that starts while the confirmation is open (the
    // update card's Install, a scheduled run) disables its confirm, as it
    // disables the list's own Install. The page learns `busy` from a reload
    // of `/api/update`, driven here by the dialog's own `refresh` event.
    // **[MUTATION]** drop `|| !!update.busy`: red.
    it('disables the consent while a job is running', async () => {
      const { w, table } = await mountView({ '/api/update': strangerOffer() })
      await pressInstall(w)
      const confirm = () => document.body.querySelector<HTMLButtonElement>('[data-third-party-install-confirm]')!
      expect(confirm().disabled).toBe(false)
      ;(table as Record<string, unknown>)['/api/update'] = { ...strangerOffer(), busy: 'Installing radio…' }
      w.findComponent({ name: 'InstallablesDialog' }).vm.$emit('refresh')
      await flushPromises()
      expect(confirm().disabled).toBe(true)
    })

    it('sends nothing when the confirmation is closed, and gives the list back', async () => {
      const { w, posts } = await mountView({ '/api/update': strangerOffer() })
      await pressInstall(w)
      const close = document.body.querySelector('[data-third-party-install-dialog] [data-slot="dialog-close"]')
      ;(close as HTMLElement).click()
      await flushPromises()
      expect(document.body.querySelector('[data-third-party-install-dialog]')).toBeNull()
      expect(document.body.querySelector('[data-installables-dialog]')).not.toBeNull()
      expect(posts.filter((p) => p.url === '/api/update/install')).toEqual([])
    })
  })

  it('groups the kinds of a same plugin on a single row', async () => {
    // The table must show the unit being manipulated: the toggle applies to
    // the plugin, not to one of its kinds.
    const wrapper = await mountWithStatus({
      plugins: [
        { name: 'files', kind: 'source', connected: true, admin: true },
        { name: 'files', kind: 'metadata', connected: true, admin: true },
        { name: 'cd', kind: 'unknown', connected: false, admin: false, disabled: true },
      ],
      active_source: 'files',
    })
    const rows = wrapper.findAll('[data-plugin-row]')
    expect(rows).toHaveLength(2)
    // Translated (m5), not the raw wire words: 'source, metadata' would pass
    // a French reader by, silently, exactly the inconsistency this closes.
    expect(kindTitles(rows[0]!)).toEqual(['source', 'métadonnées'])
  })

  it('toggles a plugin and reloads', async () => {
    const wrapper = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'source', connected: true, admin: false }],
      active_source: 'cd',
    })
    await wrapper.find('[data-plugin-toggle]').trigger('click')
    await flushPromises()
    expect(api.put).toHaveBeenCalledWith('/api/plugins/cd/enabled', { enabled: false })
  })

  it('says why when the core refuses', async () => {
    vi.mocked(api.put).mockResolvedValueOnce('plugins.toml is read-only')
    const wrapper = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'source', connected: true, admin: false }],
      active_source: 'cd',
    })
    await wrapper.find('[data-plugin-toggle]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('plugins.toml is read-only')
  })

  // Today, `replace_plugin_lines` on the core side (status.rs) replaces all the
  // lines of a name as one block: either real kinds, or a single synthetic
  // "unknown" — never a mix. This guard does not depend on it: it checks the
  // display for a set of lines the server does not produce yet, in both
  // orders, to prove that the grouping does not rely on arrival order.
  it('never shows unknown next to a real kind: real then unknown', async () => {
    const wrapper = await mountWithStatus({
      plugins: [
        { name: 'x', kind: 'source', connected: true, admin: false },
        { name: 'x', kind: 'unknown', connected: true, admin: false },
      ],
      active_source: '',
    })
    expect(kindTitles(wrapper)).toEqual(['source'])
  })

  it('never shows unknown next to a real kind: unknown then real', async () => {
    const wrapper = await mountWithStatus({
      plugins: [
        { name: 'x', kind: 'unknown', connected: true, admin: false },
        { name: 'x', kind: 'source', connected: true, admin: false },
      ],
      active_source: '',
    })
    expect(kindTitles(wrapper)).toEqual(['source'])
  })

  it('a half-connected plugin does not read as connected', async () => {
    // The existing grouping test alone connects both kinds: without this one,
    // a regression doing an OR instead of an AND would go unnoticed.
    const wrapper = await mountWithStatus({
      plugins: [
        { name: 'files', kind: 'source', connected: true, admin: false },
        { name: 'files', kind: 'metadata', connected: false, admin: false },
      ],
      active_source: 'files',
    })
    expect(wrapper.find('[data-plugin-state]').text()).toBe('unavailable')
  })

  const gap = (contract: string, plugin: [number, number], core: [number, number]) => ({
    contract,
    plugin: { major: plugin[0], minor: plugin[1] },
    core: { major: core[0], minor: core[1] },
  })
  const rowNamed = (w: Awaited<ReturnType<typeof mountWithStatus>>, name: string) =>
    w.findAll('[data-plugin-row]').find((r) => r.get('[data-plugin-name]').text() === name)!
  const stateText = (row: ReturnType<typeof rowNamed>) =>
    row.get('[data-plugin-state]').text().replace(/\s+/g, ' ')
  const badge = (row: ReturnType<typeof rowNamed>) => row.get('[data-plugin-state] [data-slot="badge"]')

  it('names the contract a refused plugin was built for', async () => {
    // The numbers must reach the screen through the catalog, never
    // concatenated, and the **whole** sentence is asserted: `found` and
    // `expected` swapped would tell the operator to install exactly the binary
    // they already have, and a side-by-side `toContain` would not notice.
    const w = await mountWithStatus({
      plugins: [{
        name: 'radio', kind: 'unknown', connected: false, admin: false,
        incompatible: { reason: 'major', gaps: [gap('display', [2, 0], [1, 0])] },
      }],
      active_source: '',
      contracts: { display: { major: 1, minor: 0 } },
    })
    const row = rowNamed(w, 'radio')
    // The contract is named in the reader's language (`plugin_kind_display`),
    // never by its wire word.
    expect(stateText(row)).toBe('Contrat « affichage » incompatible : construit pour 2.0, ce cœur parle 1.0')
    expect(badge(row).classes()).toContain('bg-destructive')
    // The raw key must never reach the screen: that is what a missing catalog
    // entry looks like.
    expect(row.text()).not.toContain('plugin_incompatible')
  })

  it('lists every contract of a refusal', async () => {
    const w = await mountWithStatus({
      plugins: [{
        name: 'mpd', kind: 'display', connected: false, admin: false,
        incompatible: { reason: 'major', gaps: [gap('display', [2, 0], [1, 0]), gap('input', [3, 1], [1, 0])] },
      }],
      active_source: '',
      contracts: {},
    })
    const text = stateText(rowNamed(w, 'mpd'))
    expect(text).toContain('Contrat « affichage » incompatible : construit pour 2.0, ce cœur parle 1.0')
    expect(text).toContain('Contrat « entrée » incompatible : construit pour 3.1, ce cœur parle 1.0')
  })

  it('says a pre-contract plugin must be updated', async () => {
    // The badge tests `!== undefined` on the refusal object, so no `found`
    // value (0 included) can make a refusal read as "no refusal".
    const w = await mountWithStatus({
      plugins: [{ name: 'radio', kind: 'unknown', connected: false, admin: false, incompatible: { reason: 'legacy', found: 1 } }],
      active_source: '',
      contracts: {},
    })
    const row = rowNamed(w, 'radio')
    expect(stateText(row)).toBe('Construit pour un protocole ancien (1) ; mettez à jour ce greffon')
    expect(badge(row).classes()).toContain('bg-destructive')
  })

  it('says which contract is missing or unexpected', async () => {
    const w = await mountWithStatus({
      plugins: [
        { name: 'a', kind: 'unknown', connected: false, admin: false, incompatible: { reason: 'missing_contract', contract: 'input' } },
        { name: 'b', kind: 'unknown', connected: false, admin: false, incompatible: { reason: 'unexpected_contract', contract: 'admin' } },
      ],
      active_source: '',
      contracts: {},
    })
    expect(stateText(rowNamed(w, 'a'))).toBe('Annonce sa partie « entrée » sans la version de ce contrat')
    // `admin` has no kind of its own: `plugin_kind_admin` names it.
    expect(stateText(rowNamed(w, 'b'))).toBe("Annonce le contrat « administration », qu'il ne sert pas")
  })

  it('shows the version each plugin announced', async () => {
    // They legitimately differ once a single plugin has been replaced, which is
    // the whole point of packaging them separately.
    const w = await mountWithStatus({
      plugins: [{ name: 'radio', kind: 'source', connected: true, admin: false, version: '0.2.1' }],
      active_source: '',
      contracts: {},
    })
    const row = w.findAll('[data-plugin-row]').find((r) => r.get('[data-plugin-name]').text() === 'radio')!
    expect(row.text()).toContain('0.2.1')
  })

  const LIMITED_TEXT =
    'Limité — contrat « affichage » 1.1, ce cœur parle 1.0 : certaines fonctions de ce greffon sont inactives ; mettez à jour le cœur'
  const LIMITED_INPUT_TEXT =
    'Limité — contrat « entrée » 1.2, ce cœur parle 1.0 : certaines fonctions de ce greffon sont inactives ; mettez à jour le cœur'

  it('shows a limited plugin as limited, with the contract', async () => {
    // Fully wired — `connected: true` — so the badge must not say a bare
    // "connected": that would hide that some of its features are inactive.
    const w = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'display', connected: true, admin: false, limited: [gap('display', [1, 1], [1, 0])] }],
      active_source: '',
      contracts: {},
    })
    const row = rowNamed(w, 'cd')
    expect(stateText(row)).toBe(LIMITED_TEXT)
    expect(badge(row).classes()).not.toContain('bg-destructive')
    expect(badge(row).classes()).not.toContain('bg-secondary')
    expect(row.text()).not.toContain('plugin_limited')
  })

  it('a limited plugin that is busy reads as busy', async () => {
    // A real fault outranks the limitation, in the label and in the variant.
    const w = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'display', connected: true, busy: true, admin: false, limited: [gap('display', [1, 1], [1, 0])] }],
      active_source: '',
      contracts: {},
    })
    expect(stateText(rowNamed(w, 'cd'))).toBe('occupé')
  })

  it('a limited plugin whose socket failed reads as unavailable', async () => {
    // The core sets `limited` from the announcement alone, whether or not the
    // socket connect that follows succeeds, so `limited` with
    // `connected: false` is a real combination. The more urgent fact (this
    // attempt failed) must win: a defect an earlier review caught with a probe
    // test on the same rung, when it was still named `catalog_unknown`.
    const w = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'display', connected: false, admin: false, limited: [gap('display', [1, 1], [1, 0])] }],
      active_source: '',
      contracts: {},
    })
    const row = rowNamed(w, 'cd')
    expect(stateText(row)).toBe('unavailable')
    expect(row.text()).not.toContain('plugin_limited')
  })

  it('a plugin limited on one contract reads it once, though every line carries it', async () => {
    // The shape the core really sends: it stamps the plugin's **whole** list
    // of limited contracts on every line of that plugin (`announced_plugin_line`
    // in main.rs), so mpd's display and input lines both carry the display
    // gap. One sentence, not two: the merge de-duplicates by contract.
    const w = await mountWithStatus({
      plugins: [
        { name: 'mpd', kind: 'display', connected: true, admin: false, limited: [gap('display', [1, 1], [1, 0])] },
        { name: 'mpd', kind: 'input', connected: true, admin: false, limited: [gap('display', [1, 1], [1, 0])] },
      ],
      active_source: '',
      contracts: {},
    })
    expect(stateText(rowNamed(w, 'mpd'))).toBe(LIMITED_TEXT)
  })

  it('a plugin limited on two contracts reads both, once each', async () => {
    const both = [gap('display', [1, 1], [1, 0]), gap('input', [1, 2], [1, 0])]
    const w = await mountWithStatus({
      plugins: [
        { name: 'mpd', kind: 'display', connected: true, admin: false, limited: both },
        { name: 'mpd', kind: 'input', connected: true, admin: false, limited: both },
      ],
      active_source: '',
      contracts: {},
    })
    expect(stateText(rowNamed(w, 'mpd'))).toBe(`${LIMITED_TEXT} · ${LIMITED_INPUT_TEXT}`)
  })

  it('a wired plugin with nothing limited reads as plain connected', async () => {
    // The mirror case: no `limited` in the payload at all — what an
    // up-to-date plugin announces. It must read as plain "connected".
    const w = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'source', connected: true, admin: false }],
      active_source: '',
    })
    const row = w.findAll('[data-plugin-row]').find((r) => r.get('[data-plugin-name]').text() === 'cd')!
    expect(row.get('[data-plugin-state]').text()).toBe('connecté')
  })

  it('encodes the plugin name in the toggle URL', async () => {
    const wrapper = await mountWithStatus({
      plugins: [{ name: 'my plugin', kind: 'source', connected: true, admin: false }],
      active_source: 'my plugin',
    })
    await wrapper.find('[data-plugin-toggle]').trigger('click')
    await flushPromises()
    expect(api.put).toHaveBeenCalledWith('/api/plugins/my%20plugin/enabled', { enabled: false })
  })

  // Fix 4 of the final review: disabling the active source can cost up to 15 s
  // if the incoming or the outgoing one does not answer. Without an in-flight
  // marker, the switch stayed clickable — and clickable twice — during that
  // whole window.
  it('disables the switch while the toggle is in flight, re-enables it afterwards', async () => {
    let resolve: (v: string | null) => void = () => {}
    const inFlight = new Promise<string | null>((r) => { resolve = r })
    vi.mocked(api.put).mockReturnValueOnce(inFlight)
    const wrapper = await mountWithStatus({
      plugins: [{ name: 'cd', kind: 'source', connected: true, admin: false }],
      active_source: 'cd',
    })

    await wrapper.find('[data-plugin-toggle]').trigger('click')
    expect(wrapper.find('[data-plugin-toggle]').attributes('disabled')).toBeDefined()
    // Still in flight: a second click must not double the call.
    await wrapper.find('[data-plugin-toggle]').trigger('click')
    expect(api.put).toHaveBeenCalledTimes(1)

    resolve(null)
    await flushPromises()
    expect(wrapper.find('[data-plugin-toggle]').attributes('disabled')).toBeUndefined()
  })

  // Ruling 13: a declared plugin whose binary is absent must read as
  // something to fix, not as dead. `toBe`, not `toContain` — "Mort — non
  // installé" would also pass `toContain`, which is exactly the confusion
  // this state exists to forbid.
  it('says a plugin is not installed rather than dead when its binary is absent', async () => {
    const w = await mountWithStatus({
      plugins: [{ name: 'mpd', kind: 'source', connected: false, admin: false, missing_binary: true }],
      active_source: 'radio',
      contracts: {},
    })
    expect(w.get('[data-plugin-row] [data-plugin-state]').text()).toBe('Non installé')
  })

  // Ruling 65: the fixture is `undeclared_binary: true` on a `/api/status`
  // line, not `declared`/`binary_present` (those live on `ComponentOffer`,
  // reached through `/api/update`, which `mountWithStatus` does not touch).
  it('offers the two gestures that end an undeclared binary, and no repair', async () => {
    const w = await mountWithStatus({
      plugins: [
        { name: 'mpd', kind: 'unknown', connected: false, admin: false, undeclared_binary: true },
      ],
      active_source: 'radio',
      contracts: {},
    })
    const row = w.get('[data-plugin-row]')
    expect(row.find('[data-plugin-declare]').exists()).toBe(true)
    expect(row.find('[data-plugin-remove-binary]').exists()).toBe(true)
    // Nothing repairs this state on its own: it is what a hand edit or an
    // interrupted uninstall leaves, not a fault with an "Install" or an
    // "Uninstall" gesture of its own.
    expect(row.find('[data-plugin-install]').exists()).toBe(false)
    expect(row.find('[data-plugin-uninstall]').exists()).toBe(false)
    expect(row.get('[data-plugin-state]').text()).toBe('Installé mais non déclaré')
  })

  // The sibling of the test above, and the pair is the point: the same
  // `undeclared_binary` row offers both gestures, or neither, on this one
  // flag. It is what an owner met — an uninstall answers as soon as the
  // erasure is queued, so the plugin reappeared here at once offering to
  // remove a binary already on its way out, which read as a job left half
  // done.
  it('withholds both gestures while the binary is already being erased', async () => {
    const w = await mountWithStatus({
      plugins: [
        {
          name: 'mpd', kind: 'unknown', connected: false, admin: false,
          undeclared_binary: true, binary_file: 'ritornello-plugin-mpd',
          removal_pending: true,
        },
      ],
      active_source: 'radio',
      contracts: {},
    })
    const row = w.get('[data-plugin-row]')
    expect(row.find('[data-plugin-declare]').exists()).toBe(false)
    expect(row.find('[data-plugin-remove-binary]').exists()).toBe(false)
    // And the row says what is happening instead of what could be asked for.
    expect(row.get('[data-plugin-state]').text()).toBe('Effacement du binaire…')
  })

  // A privileged component (`files` today) is installed and removed by
  // `ritornello-install`, never by this table, in every state its row can be
  // in. The row used to say so with a sentence in the actions cell, which is
  // what made the card too wide to fit. It now shows the very buttons an
  // ordinary row would, disabled, each carrying the sentence as its native
  // `title`. Three choices, all pinned below:
  //  - a **disabled real button**, so that no gesture can fire (a disabled
  //    button emits no click, is skipped by the tab order, and a screen reader
  //    announces it as unavailable);
  //  - wrapped in a span that carries the same `title`, because a disabled
  //    button receives no hover event in some browsers and the tooltip would
  //    never show; the button itself is `pointer-events-none` so that the
  //    hover lands on the span;
  //  - `aria-describedby` on the button, pointing at a screen-reader-only copy
  //    of the sentence, so that "why" is read out and not only shown.
  // Each test has both halves: the privileged row is disabled and explained,
  // the ordinary row on the very same page is enabled and silent, and the
  // click is pressed on both — a click that fires on a privileged row is the
  // one thing this must never allow.
  const NOTE = 'Composant privilégié : installez-le ou désinstallez-le avec ritornello-install.'

  /** One `/api/update` payload offering every named component at 1.0.0. */
  function offering(...names: string[]) {
    return {
      outcome: { kind: 'ok' },
      release_version: '1.0.0',
      release_url: null,
      last_check_unix_s: 1,
      components: names.map((name) => ({
        name, kind: 'plugin', declared: true, binary_present: false,
        installed: null, offered: '1.0.0', availability: 'binary_missing',
      })),
      busy: null,
      last_rollback: null,
    }
  }

  function rowOf(w: VueWrapper, name: string) {
    return w.findAll('[data-plugin-row]').find((r) => r.get('[data-plugin-name]').text() === name)!
  }

  /** What a privileged gesture must look like: unavailable, and saying why. */
  function expectExplainedDisabled(button: Pick<DOMWrapper<Element>, 'attributes' | 'element'>) {
    expect(button.attributes('disabled')).toBeDefined()
    // M3: the sentence is on the wrapper only (it is what shows on hover over
    // a disabled button) and reaches a screen reader through
    // `aria-describedby` — a `title` on the button too made it read twice.
    expect(button.attributes('title')).toBeUndefined()
    expect(button.element.parentElement!.getAttribute('title')).toBe(NOTE)
    const describedBy = button.attributes('aria-describedby')!
    expect(describedBy).toBeTruthy()
    expect(document.getElementById(describedBy)!.textContent).toBe(NOTE)
  }

  /** What an ordinary gesture must look like: available, and not explained. */
  function expectPlainEnabled(button: Pick<DOMWrapper<Element>, 'attributes' | 'element'>) {
    expect(button.attributes('disabled')).toBeUndefined()
    expect(button.attributes('title')).toBeUndefined()
    expect(button.attributes('aria-describedby')).toBeUndefined()
  }

  it('shows Uninstall disabled and explained for a privileged plugin, enabled for an ordinary one', async () => {
    const { w, posts, deletes } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'files', kind: 'source', connected: true, admin: false, privileged: true },
          { name: 'radio', kind: 'source', connected: true, admin: false },
        ],
        active_source: 'radio',
        contracts: {},
      },
    })
    const files = rowOf(w, 'files')
    const radio = rowOf(w, 'radio')

    // The sentence no longer sits in the row.
    expect(files.find('[data-plugin-privileged-note]').exists()).toBe(false)

    const filesButton = files.get('[data-plugin-uninstall]')
    expectExplainedDisabled(filesButton)
    expect(filesButton.text()).toBe('Désinstaller')
    // On a phone, a bin alone: the word is kept for a screen reader only. The
    // owner's report: mpd's two kind icons and the word did not fit a row.
    const icon = filesButton.get('[data-plugin-uninstall-icon]')
    expect(icon.classes()).toContain('md:hidden')
    expect(icon.attributes('aria-hidden')).toBe('true')
    expect(filesButton.get('.max-md\\:sr-only').text()).toBe('Désinstaller')
    await filesButton.trigger('click')
    ;(filesButton.element as HTMLElement).click()
    await flushPromises()
    expect(document.body.querySelector('[data-plugin-uninstall-dialog]')).toBeNull()
    expect(posts).toEqual([])
    expect(deletes).toEqual([])

    const radioButton = radio.get('[data-plugin-uninstall]')
    expectPlainEnabled(radioButton)
    await radioButton.trigger('click')
    await flushPromises()
    expect(document.body.querySelector('[data-plugin-uninstall-dialog]')).not.toBeNull()
  })

  // The same again for a row whose binary is missing: Install must be the
  // button, disabled, even though the release offers `files` — without the
  // offer it would be disabled anyway, and the test would prove nothing.
  it('shows Install disabled and explained on a privileged missing_binary row, enabled on an ordinary one', async () => {
    const { w, posts } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'files', kind: 'unknown', connected: false, admin: false, missing_binary: true, privileged: true },
          { name: 'mpd', kind: 'unknown', connected: false, admin: false, missing_binary: true },
        ],
        active_source: 'radio',
        contracts: {},
      },
      '/api/update': offering('files', 'mpd'),
    })
    const files = rowOf(w, 'files')
    const mpd = rowOf(w, 'mpd')

    expect(files.find('[data-plugin-privileged-note]').exists()).toBe(false)
    const filesButton = files.get('[data-plugin-install]')
    expectExplainedDisabled(filesButton)
    expect(filesButton.text()).toBe('Installer')
    await filesButton.trigger('click')
    ;(filesButton.element as HTMLElement).click()
    await flushPromises()
    expect(posts).toEqual([])

    const mpdButton = mpd.get('[data-plugin-install]')
    expectPlainEnabled(mpdButton)
    await mpdButton.trigger('click')
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/update/install', body: { components: ['mpd'] } })
  })

  // Reported from the device: plugins installed from this page did not show
  // up in this table until F5. The poll armed after the install only re-read
  // `/api/update`, and this table is drawn from `/api/status` — which the
  // worker has already changed by the time it clears `busy`, since it starts
  // the plugin first (`start_declared_plugin` / `restart_plugin`). So the end
  // of the job is the moment to re-read the plugins, and this test drives the
  // whole gesture through the timers: enqueue, busy, idle.
  it('re-reads the plugin table once the install job is over', async () => {
    vi.useFakeTimers()
    try {
      const { w, spy, table } = await mountView({
        '/api/status': {
          plugins: [{ name: 'mpd', kind: 'unknown', connected: false, admin: false, missing_binary: true }],
          active_source: 'radio',
          contracts: {},
        },
        '/api/update': offering('mpd'),
      })
      await rowOf(w, 'mpd').get('[data-plugin-install]').trigger('click')
      await flushPromises()

      const tables = table as Record<string, unknown>
      tables['/api/update'] = { ...offering('mpd'), busy: 'Installing mpd…' }
      await vi.advanceTimersByTimeAsync(2000)
      const statusReadsWhileBusy = spy.mock.calls.filter((c) => c[0] === '/api/status').length

      // The worker has placed and started the plugin, then cleared `busy`.
      tables['/api/status'] = {
        plugins: [{ name: 'mpd', kind: 'input', connected: true, admin: true }],
        active_source: 'radio',
        contracts: {},
      }
      tables['/api/update'] = { ...offering(), busy: null }
      await vi.advanceTimersByTimeAsync(2000)

      expect(spy.mock.calls.filter((c) => c[0] === '/api/status').length)
        .toBeGreaterThan(statusReadsWhileBusy)
      expect(rowOf(w, 'mpd').find('[data-plugin-install]').exists()).toBe(false)
      expect(rowOf(w, 'mpd').find('[data-admin-link]').exists()).toBe(true)
    } finally {
      vi.useRealTimers()
    }
  })

  // And for an undeclared binary, which offers two gestures: Declare (the
  // same download-then-refuse as Install) and "Remove the binary" (which
  // would erase the plugin binary alone and leave the root helper, its unit
  // and its polkit rule behind). Both are shown, both disabled.
  it('shows Declare and Remove the binary disabled and explained on a privileged undeclared_binary row', async () => {
    const { w, posts, deletes } = await mountView({
      '/api/status': {
        plugins: [
          {
            name: 'files', kind: 'unknown', connected: false, admin: false,
            undeclared_binary: true, binary_file: 'ritornello-plugin-files', privileged: true,
          },
          {
            name: 'mpd', kind: 'unknown', connected: false, admin: false,
            undeclared_binary: true, binary_file: 'ritornello-plugin-mpd',
          },
        ],
        active_source: 'radio',
        contracts: {},
      },
      '/api/update': offering('files', 'mpd'),
    })
    const files = rowOf(w, 'files')
    const mpd = rowOf(w, 'mpd')

    expect(files.find('[data-plugin-privileged-note]').exists()).toBe(false)
    const declare = files.get('[data-plugin-declare]')
    const remove = files.get('[data-plugin-remove-binary]')
    expectExplainedDisabled(declare)
    expectExplainedDisabled(remove)
    for (const b of [declare, remove]) {
      await b.trigger('click')
      ;(b.element as HTMLElement).click()
    }
    await flushPromises()
    expect(posts).toEqual([])
    expect(deletes).toEqual([])
    expect(document.body.querySelector('[data-plugin-remove-binary-dialog]')).toBeNull()

    expectPlainEnabled(mpd.get('[data-plugin-declare]'))
    expectPlainEnabled(mpd.get('[data-plugin-remove-binary]'))
    await mpd.get('[data-plugin-remove-binary]').trigger('click')
    await flushPromises()
    expect(document.body.querySelector('[data-plugin-remove-binary-dialog]')).not.toBeNull()
  })

  // The order arrows moved into the plugin's own cell, beside the drag
  // handle, when their column went. They must still be found there, and
  // still sit apart from the name (`[data-plugin-name]` is the name alone).
  it('keeps the order arrows in the first cell, beside the name', async () => {
    const w = await mountWithStatus({
      plugins: [
        { name: 'radio', kind: 'source', connected: true, admin: false },
        { name: 'cd', kind: 'source', connected: false, admin: false },
      ],
      active_source: 'radio',
    })
    const first = w.findAll('[data-plugin-row]')[0]!.findAll('td')[0]!
    expect(first.find('[data-plugin-up]').exists()).toBe(true)
    expect(first.find('[data-plugin-down]').exists()).toBe(true)
    expect(first.get('[data-plugin-name]').text()).toBe('radio')
  })

  // An undeclared binary has no line in `plugins.toml` to move, so it has no
  // arrows — and, now that they share the first cell, no gap where they were.
  it('shows no order arrows for an undeclared binary', async () => {
    const w = await mountWithStatus({
      plugins: [
        { name: 'radio', kind: 'source', connected: true, admin: false },
        { name: 'mpd', kind: 'unknown', connected: false, admin: false, undeclared_binary: true },
      ],
      active_source: 'radio',
    })
    expect(rowOf(w, 'radio').find('[data-plugin-up]').exists()).toBe(true)
    expect(rowOf(w, 'mpd').find('[data-plugin-up]').exists()).toBe(false)
    expect(rowOf(w, 'mpd').find('[data-plugin-down]').exists()).toBe(false)
  })

  it('disables the up arrow on the first row and the down arrow on the last', async () => {
    const w = await mountWithStatus({
      plugins: [
        { name: 'radio', kind: 'source', connected: true, admin: false },
        { name: 'cd', kind: 'source', connected: false, admin: false },
      ],
      active_source: 'radio',
    })
    const rows = w.findAll('[data-plugin-row]')
    expect(rows[0]!.get('[data-plugin-up]').attributes('disabled')).toBeDefined()
    expect(rows[0]!.get('[data-plugin-down]').attributes('disabled')).toBeUndefined()
    expect(rows[1]!.get('[data-plugin-up]').attributes('disabled')).toBeUndefined()
    expect(rows[1]!.get('[data-plugin-down]').attributes('disabled')).toBeDefined()
  })

  // I3 (fix round 1): the table's own Install button, not only the update
  // dialog's switch, must refuse a component the release does not currently
  // offer — one mutation per operand, so two tests rather than one.
  it('disables Install on a missing_binary row the release does not currently offer', async () => {
    const { w } = await mountView({
      '/api/status': {
        plugins: [{ name: 'mpd', kind: 'source', connected: false, admin: false, missing_binary: true }],
        active_source: 'radio',
      },
      '/api/update': {
        outcome: { kind: 'ok' },
        release_version: '1.0.0',
        release_url: null,
        last_check_unix_s: 1,
        components: [
          {
            name: 'mpd', kind: 'plugin', declared: true, binary_present: false,
            installed: null, offered: null, availability: 'binary_missing',
          },
        ],
        busy: null,
        last_rollback: null,
      },
    })
    expect(w.get('[data-plugin-install]').attributes('disabled')).toBeDefined()
  })

  it('enables Install on a missing_binary row the release does currently offer', async () => {
    const { w } = await mountView({
      '/api/status': {
        plugins: [{ name: 'mpd', kind: 'source', connected: false, admin: false, missing_binary: true }],
        active_source: 'radio',
      },
      '/api/update': {
        outcome: { kind: 'ok' },
        release_version: '1.0.0',
        release_url: null,
        last_check_unix_s: 1,
        components: [
          {
            name: 'mpd', kind: 'plugin', declared: true, binary_present: false,
            installed: null, offered: '1.0.0', availability: 'binary_missing',
          },
        ],
        busy: null,
        last_rollback: null,
      },
    })
    expect(w.get('[data-plugin-install]').attributes('disabled')).toBeUndefined()
  })

  // I4 (fix round 1): the arrows must send the request ruling 77 §2 built a
  // reader for, and that reader must actually show the toast. The wire
  // shape moved from a ±1 `delta` to an absolute `to`, but each arrow still
  // computes its own neighbouring position — one write either way.
  it('sends a target position up and down to the move route', async () => {
    const { w, posts } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'radio', kind: 'source', connected: true, admin: false },
          { name: 'cd', kind: 'source', connected: false, admin: false },
        ],
        active_source: 'radio',
      },
    })
    await w.findAll('[data-plugin-row]')[1]!.get('[data-plugin-up]').trigger('click')
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/plugins/cd/move', body: { to: 0 } })

    // Re-queried rather than reused: the successful move above triggers a
    // reload, and a stale wrapper reference is not what this test means to
    // exercise.
    await w.findAll('[data-plugin-row]')[0]!.get('[data-plugin-down]').trigger('click')
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/plugins/radio/move', body: { to: 1 } })
  })

  // The drag handle: a gesture the arrows cannot make, since it can cross
  // several ranks at once. The list reports two positions among the declared
  // plugins; the view turns the first into a name and sends the second as `to`,
  // the convention `move_entry` implements server-side. SortableJS itself is
  // not exercised here (jsdom has no pointer drag): the list's own tests cover
  // the gesture, this one covers what the view does with its answer.
  // `ReorderList` is generic, which `findComponent`'s typing cannot follow.
  const reorderList = (w: VueWrapper) =>
    w.findComponent(ReorderList as never) as unknown as { props(k: string): unknown }
  type Row = { name: string }
  const dropHandler = (w: VueWrapper) =>
    reorderList(w).props('onMove') as (from: number, to: number, item: Row) => Promise<void>

  const threePlugins = {
    plugins: [
      { name: 'radio', kind: 'source', connected: true, admin: false },
      { name: 'cd', kind: 'source', connected: false, admin: false },
      { name: 'files', kind: 'source', connected: false, admin: false },
    ],
    active_source: 'radio',
  }

  it('dragging a row sends its position among declared plugins', async () => {
    const { w, posts } = await mountView({ '/api/status': threePlugins })
    await dropHandler(w)(0, 2, { name: 'radio' })
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/plugins/radio/move', body: { to: 2 } })
  })

  // `from` counts the list as it was when the finger grabbed the row; a
  // status poll that changed the declared plugins during the drag shifts the
  // view's own list under it. The list hands over the row it actually held,
  // and that row is what the view moves -- here `cd`, while position 0 of the
  // current list is `radio`.
  it('a drop moves the row the list hands over, not the one now at its position', async () => {
    const { w, posts } = await mountView({ '/api/status': threePlugins })
    await dropHandler(w)(0, 2, { name: 'cd' })
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/plugins/cd/move', body: { to: 2 } })
    expect(posts.filter((p) => p.url.endsWith('/move'))).toHaveLength(1)
  })

  // An undeclared row in the middle is not counted: `to` is a position among
  // the declared rows, the one `move_entry` expects, never an index in the
  // table.
  it('a drop past an undeclared row sends a position among the declared ones', async () => {
    const { w, posts } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'radio', kind: 'source', connected: true, admin: false },
          { name: 'mpd', kind: 'unknown', connected: false, admin: false, undeclared_binary: true },
          { name: 'cd', kind: 'source', connected: false, admin: false },
        ],
        active_source: 'radio',
      },
    })
    await dropHandler(w)(1, 0, { name: 'cd' })
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/plugins/cd/move', body: { to: 0 } })
  })

  // The arrows are disabled while any row is busy (a toggle can take 15 s);
  // the handles must be too, or a drop during that window would snap back
  // with no word, `movePlugin` returning early on the busy row.
  it('locks the drag while a row is busy, as it does the arrows', async () => {
    let resolve: (v: string | null) => void = () => {}
    vi.mocked(api.put).mockReturnValueOnce(new Promise<string | null>((r) => { resolve = r }))
    const { w } = await mountView({ '/api/status': threePlugins })
    expect(reorderList(w).props('disabled')).toBe(false)
    await w.findAll('[data-plugin-toggle]')[1]!.trigger('click')
    expect(reorderList(w).props('disabled')).toBe(true)
    expect(w.find('[data-reorder-handle]').classes()).toContain('cursor-not-allowed')
    resolve(null)
    await flushPromises()
    expect(reorderList(w).props('disabled')).toBe(false)
  })

  it('an undeclared row is neither marked nor handled', async () => {
    const { w } = await mountView({
      '/api/status': {
        plugins: [
          { name: 'radio', kind: 'source', connected: true, admin: false },
          { name: 'mpd', kind: 'unknown', connected: false, admin: false, undeclared_binary: true },
          { name: 'cd', kind: 'source', connected: false, admin: false },
        ],
        active_source: 'radio',
      },
    })
    const rows = w.findAll('[data-plugin-row]')
    expect(rows).toHaveLength(3)
    for (const i of [0, 2]) {
      expect(rows[i]!.attributes('data-reorder-item')).toBeDefined()
      expect(rows[i]!.find('[data-reorder-handle]').exists()).toBe(true)
    }
    expect(rows[1]!.attributes('data-reorder-item')).toBeUndefined()
    expect(rows[1]!.find('[data-reorder-handle]').exists()).toBe(false)
  })

  it('the move handler waits for the refresh', async () => {
    const { w, spy } = await mountView({ '/api/status': threePlugins })
    const statusFetches = () => spy.mock.calls.filter(([url]) => url === '/api/status').length
    const before = statusFetches()
    const pending = dropHandler(w)(0, 2, { name: 'radio' }) as Promise<void>
    let settled = false
    void pending.then(() => { settled = true })
    // The POST is in flight, the refresh has not been requested yet.
    expect(settled).toBe(false)
    expect(statusFetches()).toBe(before)
    await pending
    // Resolved only once the follow-up status fetch was made.
    expect(statusFetches()).toBe(before + 1)
  })

  it('toasts the server refusal when an arrow is pressed past the end of a stale list', async () => {
    // A middle row, whose arrows are both enabled client-side: this is the
    // "second tab" ruling 77 §2 describes — the button the operator presses
    // looks perfectly legal, and only the server (reading a manifest a first
    // tab has since changed) knows it no longer is. Pressing an end arrow
    // instead would prove nothing: a native `disabled` button never dispatches
    // a click at all, and a mounted test that pressed one would only be
    // measuring jsdom's own handling of that attribute.
    const { w } = await mountView(
      {
        '/api/status': {
          plugins: [
            { name: 'radio', kind: 'source', connected: true, admin: false },
            { name: 'cd', kind: 'source', connected: false, admin: false },
            { name: 'files', kind: 'source', connected: false, admin: false },
          ],
          active_source: 'radio',
        },
      },
      undefined,
      "'cd' is already at that end of the list; the page was out of date.",
    )
    const rows = w.findAll('[data-plugin-row]')
    await rows[1]!.get('[data-plugin-up]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith(
      "'cd' is already at that end of the list; the page was out of date.",
    )
  })

  it('asks for confirmation before uninstalling, and says the configuration is kept', async () => {
    const { w, deletes } = await mountView({
      '/api/status': {
        plugins: [{ name: 'cd', kind: 'source', connected: true, admin: false }],
        active_source: 'cd',
      },
    })
    await w.get('[data-plugin-uninstall]').trigger('click')
    await flushPromises()
    // The click opens a confirmation; it does not act on its own.
    expect(deletes).toHaveLength(0)
    // Teleported (`DialogPortal`) into `document.body` itself, a sibling of
    // the mounted wrapper's own root rather than a descendant of it — same
    // reason `UpdateDialog.test.ts` queries `document.body` directly instead
    // of the wrapper.
    const dialog = document.body.querySelector('[data-plugin-uninstall-dialog]')
    expect(dialog).not.toBeNull()
    expect(dialog!.textContent).toContain('cd')
    // The one place the operator learns their stations survive.
    expect(dialog!.textContent).toContain('conservée')

    ;(document.body.querySelector('[data-plugin-uninstall-confirm]') as HTMLElement).click()
    await flushPromises()
    expect(deletes).toEqual([{ url: '/api/plugins/cd' }])
  })

  // Fix round 1, I1/M1: the backend now exists (`DELETE
  // /api/plugins/binaries/{file}`), and it must be asked for the **file**
  // name, never the component name — the two differ once the release's own
  // naming convention applies (`ritornello-plugin-mpd` vs `mpd`), and a
  // mutation that sent `p.name` here would ask the server to erase a file
  // that was never on disk under that name at all.
  it('asks for confirmation before erasing an undeclared binary, by its file name', async () => {
    const { w, deletes } = await mountView({
      '/api/status': {
        plugins: [
          {
            name: 'mpd', kind: 'unknown', connected: false, admin: false,
            undeclared_binary: true, binary_file: 'ritornello-plugin-mpd',
          },
        ],
        active_source: 'radio',
      },
    })
    await w.get('[data-plugin-remove-binary]').trigger('click')
    await flushPromises()
    expect(deletes).toHaveLength(0)
    const dialog = document.body.querySelector('[data-plugin-remove-binary-dialog]')
    expect(dialog).not.toBeNull()
    expect(dialog!.textContent).toContain('ritornello-plugin-mpd')

    ;(document.body.querySelector('[data-plugin-remove-binary-confirm]') as HTMLElement).click()
    await flushPromises()
    expect(deletes).toEqual([{ url: '/api/plugins/binaries/ritornello-plugin-mpd' }])
  })
})

describe('ConfigView — language and display', () => {
  beforeEach(resetMocks)

  it('writes the settings before the locale, so a reload cannot erase them', async () => {
    // `PUT /api/locale` reloads the whole page state behind it. Sent first,
    // it would pull the server's old settings back over the ones the owner
    // just typed — a changed date silently reverting. The order is the fix,
    // and this test is what holds it.
    const { w, puts } = await mountView({})
    // Both fields of this card moved: one ordinary setting and the
    // language. Set through the bound state rather than through the
    // Select's own menu — reka-ui reads an option's text once at mount
    // (see the repository's note on `SelectValue`), and this test is
    // about the order of two writes, not about the widget.
    const vm = w.vm as unknown as {
      settings: { date_format: string }
      lang: string
    }
    vm.settings.date_format = 'year_month_day'
    vm.lang = 'en'
    await w.vm.$nextTick()
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    const urls = puts.map((p) => p.url)
    expect(urls.indexOf('/api/settings')).toBeLessThan(urls.indexOf('/api/locale'))
  })

  it('loads the persisted fallback rather than silently defaulting to en (fix round 1, finding 4/R4)', async () => {
    // The review measured that every fixture in this file used
    // `fallback_current: 'en'` — the same value `fallback`'s own default
    // starts at — so replacing `fallback.value = locale.value
    // .fallback_current` with a hardcoded `'en'` in `loadAll` left all 94
    // tests in this file green. The real-world failure mode of that
    // mutation: a device with a persisted fallback of `fr` would show
    // English in the control, then submit `fallback: 'en'` on the next
    // unrelated save — silently wiping the stored value. A fixture whose
    // `fallback_current` is not `'en'` is the only way to tell the read
    // from the default apart.
    const { w } = await mountView({
      '/api/locale': {
        locales: ['en', 'fr', 'de'],
        current: 'fr',
        completeness: [
          { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
          { language: 'fr', complete: false, done: 0, total: 1, complete_modules: [] },
          { language: 'de', complete: false, done: 0, total: 1, complete_modules: [] },
        ],
        fallback_current: 'de',
        fallback_candidates: ['en', 'fr', 'de'],
        packs: [],
      },
    })
    const vm = w.vm as unknown as { fallback: string }
    expect(vm.fallback).toBe('de')
  })

  it('does not touch the locale route when the language was not changed', async () => {
    // Otherwise every save of a date format would reload the whole state
    // for nothing, and the page would flicker on an ordinary gesture.
    const { w, puts } = await mountView({})
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    expect(puts.map((p) => p.url)).not.toContain('/api/locale')
  })

  it('does not touch the locale route when nothing moved, even for an incomplete current language', async () => {
    // Mutation check on `localeUnchanged`'s `!incomplete || fallback.value
    // === loadedFallback.value`: with `incomplete` true, `!incomplete` is
    // false, so only the OR's second half can still make the whole
    // expression true. A `||` turned into `&&` here would send a redundant
    // PUT even though neither the language nor the fallback moved — this is
    // the one scenario (`incomplete` true, fallback genuinely unchanged)
    // where the two operators actually disagree.
    const { w, puts } = await mountView({
      '/api/locale': {
        locales: ['en', 'fr'],
        current: 'fr',
        completeness: [
          { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
          { language: 'fr', complete: false, done: 0, total: 1, complete_modules: [] },
        ],
        fallback_current: 'en',
        fallback_candidates: ['en', 'fr'],
        packs: [],
      },
    })
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    expect(puts.map((p) => p.url)).not.toContain('/api/locale')
  })

  it('never sends a fallback while staying on a complete language, even if another language in the union is incomplete', async () => {
    // Mutation check on `localeIsIncomplete`'s `c.language === code &&
    // !c.complete`: dropping the language match would make *any* incomplete
    // entry anywhere in the array mark every language "incomplete" — here
    // `fr` is incomplete but the chosen (and unchanged) language is the
    // complete `en`, so a correct implementation must still skip the whole
    // locale PUT.
    //
    // `fallback` is deliberately moved away from `loadedFallback` below:
    // with the language match dropped, `incomplete` would (wrongly) read
    // `true` off `fr`'s entry, and `!incomplete || fallback ===
    // loadedFallback` would then hinge entirely on the fallback comparison
    // — which passes as long as `fallback` never moves. Moving it is what
    // makes this test fail against that specific mutation instead of
    // passing for an unrelated reason.
    const { w, puts } = await mountView({
      '/api/locale': {
        locales: ['en', 'fr'],
        current: 'en',
        completeness: [
          { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
          { language: 'fr', complete: false, done: 0, total: 1, complete_modules: [] },
        ],
        fallback_current: 'en',
        fallback_candidates: ['en', 'fr'],
        packs: [],
      },
    })
    const vm = w.vm as unknown as { fallback: string }
    vm.fallback = 'fr'
    await w.vm.$nextTick()
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    expect(puts.map((p) => p.url)).not.toContain('/api/locale')
  })

  it('sends the settings then the language PUT, and reloads the catalog', async () => {
    // Changing the language reloads the catalogs instead of reloading the whole
    // page as the old UI did: it is `loadAll()` (and its `reload()`) that
    // replaces `location.reload()`. So the test checks that a second
    // `GET /api/i18n` does follow the two PUTs.
    const { w, spy, puts } = await mountView()
    const before = spy.mock.calls.filter((c) => c[0] === '/api/i18n').length
    expect(before).toBeGreaterThan(0) // loaded at mount

    await w.findAllComponents(Select)[3]!.vm.$emit('update:modelValue', 'en')
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()

    expect(puts).toEqual([
      {
        url: '/api/settings',
        body: {
          volume_repeat_initial_ms: 1000, volume_repeat_interval_ms: 500, startup_power: 'on',
          overlay_ms: 5000, tens_window_ms: 5000, seek_step_s: 10,
          cover_cache_budget_mio: 50, cover_download_max_mio: 2,
          cover_source_max_mio: 20, cover_max_edge_px: 640, cover_jpeg_quality: 85,
          cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16, cover_rendition: true,
          update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
          update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
        },
      },
      { url: '/api/locale', body: { locale: 'en' } },
    ])
    // The catalog was re-read after the PUTs — otherwise the UI would stay
    // displayed in the old language until the next manual reload.
    expect(spy.mock.calls.filter((c) => c[0] === '/api/i18n').length).toBeGreaterThan(before)
  })

  it('sends the fallback alongside the locale once the chosen language is incomplete', async () => {
    // Owner's rule (task 14): the fallback field only makes sense — and is
    // only submitted — when `LanguageCard`'s own control was visible, i.e.
    // the chosen language is incomplete. The test above (a complete "en")
    // pins the opposite branch: no `fallback` field at all.
    const { w, puts } = await mountView({
      '/api/locale': {
        locales: ['en', 'fr', 'de'],
        current: 'en',
        completeness: [
          { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
          { language: 'fr', complete: false, done: 0, total: 1, complete_modules: [] },
          { language: 'de', complete: true, done: 1, total: 1, complete_modules: ['core'] },
        ],
        fallback_current: 'en',
        fallback_candidates: ['en', 'fr', 'de'],
        packs: [],
      },
    })
    const vm = w.vm as unknown as { lang: string; fallback: string }
    vm.lang = 'fr'
    // Moved, not merely present: the field now travels only when the owner
    // edited the control (see the test just below for why).
    vm.fallback = 'de'
    await w.vm.$nextTick()
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()

    const localePut = puts.find((p) => p.url === '/api/locale')
    expect(localePut?.body).toEqual({ locale: 'fr', fallback: 'de' })
  })

  it('does not write back a fallback the owner never touched', async () => {
    // Final whole-branch review, device pass, finding 1. What this card
    // holds in `fallback` is what `GET /api/locale` reported, and that
    // response is clamped: a stored fallback equal to the chosen language
    // comes back as `"en"`, because it resolves nothing. Submitting it
    // unchanged — which is what a plain language change used to do — would
    // write the clamp into `state.json` and destroy the fallback the owner
    // had chosen, by the one door the "its value stays memorized" rule did
    // not watch. Reading a value is not consenting to it.
    //
    // The language really does move here (so the PUT fires at all) and the
    // chosen one really is incomplete (so the old code would have attached
    // the field): those are the two conditions under which the loss
    // happened.
    const { w, puts } = await mountView({
      '/api/locale': {
        locales: ['en', 'fr'],
        current: 'en',
        completeness: [
          { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
          { language: 'fr', complete: false, done: 0, total: 1, complete_modules: [] },
        ],
        fallback_current: 'en',
        fallback_candidates: ['en', 'fr'],
        packs: [],
      },
    })
    const vm = w.vm as unknown as { lang: string }
    vm.lang = 'fr'
    await w.vm.$nextTick()
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()

    const localePut = puts.find((p) => p.url === '/api/locale')
    expect(localePut?.body).toEqual({ locale: 'fr' })
    expect(localePut?.body).not.toHaveProperty('fallback')
  })

  it('a fallback change alone, on an unchanged incomplete language, still reaches the locale route', async () => {
    // Mutation check on the other half of `localeUnchanged`
    // (`lang.value === loadedLocale.value && (!incomplete || fallback.value
    // === loadedFallback.value)`): `lang` never moves in this test, so only
    // the second half decides whether the PUT fires at all. Dropping it (or
    // reading it backwards) would silently skip a real fallback edit.
    const { w, puts } = await mountView({
      '/api/locale': {
        locales: ['en', 'fr'],
        current: 'fr',
        completeness: [
          { language: 'en', complete: true, done: 1, total: 1, complete_modules: ['core'] },
          { language: 'fr', complete: false, done: 0, total: 1, complete_modules: [] },
        ],
        fallback_current: 'en',
        fallback_candidates: ['en', 'fr'],
        packs: [],
      },
    })
    const vm = w.vm as unknown as { lang: string; fallback: string }
    vm.fallback = 'fr'
    await w.vm.$nextTick()
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()

    const localePut = puts.find((p) => p.url === '/api/locale')
    expect(localePut?.body).toEqual({ locale: 'fr', fallback: 'fr' })
  })

  it('every dropdown follows a language change, without waiting to be opened', async () => {
    // Reported from use, twice, on two different pages. reka-ui hands an
    // option's text to its Select when that item **mounts** and never re-reads
    // it, so a label coming from `t()` froze at the language it had then:
    // changing the language reloaded the catalog, every other label on the
    // page followed, and these triggers kept the old one until the list was
    // opened — opening is what remounts the items and heals it, which is what
    // made the defect so puzzling.
    //
    // The catalog served changes between the two GETs, which is exactly what
    // the language picker causes. `mountView`'s payload table is the very
    // object its stub reads on each call, so swapping the entry mid-test is
    // enough — no second harness to keep in step with the first.
    const { w, table } = await mountView()

    expect(w.get('[data-startup-select]').text()).toContain('allumé')
    expect(w.get('[data-clock-hours-select]').text()).toContain('12 h (1:05 PM)')

    // The language change itself: the page PUTs, then re-reads the catalog.
    ;(table as Record<string, unknown>)['/api/i18n'] = {
      ...CATALOGUE,
      startup_on: 'on',
      clock_12h: '12 h (en)',
      clock_date_dmy: '31/12/2026 (en)',
      audio_default_device: 'System default',
    }
    await w.findAllComponents(Select)[3]!.vm.$emit('update:modelValue', 'en')
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()

    expect(w.get('[data-startup-select]').text()).toContain('on')
    expect(w.get('[data-startup-select]').text()).not.toContain('allumé')
    expect(w.get('[data-clock-hours-select]').text()).toBe('12 h (en)')
    expect(w.get('[data-date-format-select]').text()).toContain('(en)')
  })

  it('shows the name of the language and not its code', async () => {
    // "français" is read, "fr" is guessed. The code remains the value sent to
    // the core (checked by the PUT test above).
    const { w } = await mountView()
    const texts = w.findAllComponents(SelectItem).map((i) => i.text())
    expect(texts).toContain('Français')
    expect(texts).toContain('English')
    expect(texts).not.toContain('fr')
  })

  it('a failed settings PUT is reported and the locale route is never reached', async () => {
    // Partial failure, exactly as `saveDisplay`'s doc comment describes it:
    // the first error wins and the second write does not happen. The
    // settings PUT is always first, so with every PUT failing alike (this
    // harness's `putError` does not distinguish routes) it is the one that
    // fails, and the locale route and the reload it would have triggered are
    // never reached.
    const { w, spy } = await mountView({}, 'unknown language')
    const before = spy.mock.calls.filter((c) => c[0] === '/api/i18n').length
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('unknown language')
    // No reload: the settings PUT never succeeded, re-reading the catalogs
    // would only hide the failure behind an unchanged UI.
    expect(spy.mock.calls.filter((c) => c[0] === '/api/i18n').length).toBe(before)
  })

  // Fix round 1, finding 1: the review grepped this file for `installLanguage`,
  // `askRemoveLanguage`, `confirmRemoveLanguage`, `api/languages` and
  // `data-pack-` and found none of them — the three handlers were exercised
  // by nothing. This is the one place `api.post`'s "never rejects, may
  // return a message" contract is consumed for a real click, which is
  // exactly where an unwrapped exception once became a silent unhandled
  // rejection elsewhere in this codebase.
  it('installs a language pack: posts to the right route, acknowledges, and reloads the locale', async () => {
    const { w, spy, posts } = await mountView({
      '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
      '/api/update': freshUpdate(),
    })
    const before = spy.mock.calls.filter((c) => c[0] === '/api/locale').length
    await openAddLanguage(w)
    inDialog('[data-pack-install="de"]')!.click()
    await flushPromises()
    expect(posts).toContainEqual({ url: '/api/languages/de', body: {} })
    // Fix round 1, finding 2: some acknowledgment, not silence, for a
    // gesture that only got queued.
    expect(toast.success).toHaveBeenCalled()
    // `loadAll()` re-reads `/api/locale` right after the enqueue succeeds —
    // the re-poll/reload the handler is supposed to trigger.
    expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBeGreaterThan(before)
  })

  it('toasts the refusal from a language install and releases the busy row', async () => {
    const { w } = await mountView(
      {
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      },
      undefined,
      'nothing published for ritornello-lang-de',
    )
    await openAddLanguage(w)
    inDialog('[data-pack-install="de"]')!.click()
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('nothing published for ritornello-lang-de')
    // Released, not stuck: a handler that surfaces the error but leaves the
    // row disabled forever is the same dead end in a different costume.
    expect(inDialog<HTMLButtonElement>('[data-pack-install="de"]')!.disabled).toBe(false)
  })

  // Follow-up B: the language card lists what is installed, and what is only
  // offered sits behind "Add a language". Both halves.
  it('lists installed packs in the card, and offers the others only through the Add a language dialog', async () => {
    const { w } = await mountView({
      '/api/locale': localeWithPacks([
        packRow('fr', '0.2.1', '0.2.1'),
        packRow('de', null, '0.2.1'),
      ]),
      '/api/update': freshUpdate(),
    })
    expect(w.find('[data-pack-remove="fr"]').exists()).toBe(true)
    expect(w.find('[data-pack-install="de"]').exists()).toBe(false)
    expect(inDialog('[data-add-language-dialog]')).toBeNull()

    await openAddLanguage(w)
    expect(inDialog('[data-add-language-dialog]')).not.toBeNull()
    expect(inDialog('[data-add-language-row][data-language="de"]')).not.toBeNull()
    expect(inDialog('[data-add-language-row][data-language="fr"]')).toBeNull()
  })

  it('does not queue a second check when the update card\'s Check is already running as a dialog opens', async () => {
    vi.useFakeTimers()
    try {
      const { w, posts, table } = await mountView()
      // The device is running the check the card's button just queued.
      ;(table as Record<string, unknown>)['/api/update'] = {
        ...(freshUpdate() as object), outcome: { kind: 'never_checked' }, last_check_unix_s: null, busy: 'Checking…',
      }
      await w.find('[data-update-check]').trigger('click')
      await flushPromises()
      expect(posts.filter((p) => p.url === '/api/update/check')).toHaveLength(1)

      await openAddLanguage(w)
      expect(posts.filter((p) => p.url === '/api/update/check')).toHaveLength(1)
      expect(inDialog('[data-check-running]')).not.toBeNull()
    } finally {
      vi.useRealTimers()
    }
  })

  it('runs one check when Add a language opens on a never-checked device, then re-reads the update state and the packs', async () => {
    vi.useFakeTimers()
    try {
      // The default fixture: `never_checked`, no timestamp, no pack offered.
      const { w, spy, posts, table } = await mountView()
      await openAddLanguage(w)
      expect(posts.filter((p) => p.url === '/api/update/check')).toHaveLength(1)
      expect(inDialog('[data-check-running]')).not.toBeNull()
      expect(inDialog('[data-add-language-row]')).toBeNull()

      // The check lands: a timestamp, and the release now offers German.
      ;(table as Record<string, unknown>)['/api/update'] = freshUpdate()
      ;(table as Record<string, unknown>)['/api/locale'] =
        localeWithPacks([packRow('de', null, '0.2.1')])
      const localeReads = spy.mock.calls.filter((c) => c[0] === '/api/locale').length
      await vi.advanceTimersByTimeAsync(2000)
      await flushPromises()

      expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBeGreaterThan(localeReads)
      expect(inDialog('[data-check-running]')).toBeNull()
      expect(inDialog('[data-add-language-row][data-language="de"]')).not.toBeNull()
      expect(posts.filter((p) => p.url === '/api/update/check')).toHaveLength(1)
    } finally {
      vi.useRealTimers()
    }
  })

  it('removes a language pack through its confirmation: deletes the right route, acknowledges, and reloads', async () => {
    const { w, spy, deletes } = await mountView({
      '/api/locale': localeWithPacks([packRow('fr', '0.2.1', '0.2.1')]),
    })
    await w.find('[data-pack-remove="fr"]').trigger('click')
    await flushPromises()
    // The click opens a confirmation; it does not act on its own.
    expect(deletes).toHaveLength(0)
    const dialog = document.body.querySelector('[data-language-pack-remove-dialog]')
    expect(dialog).not.toBeNull()
    expect(dialog!.textContent).toContain('Français')

    const before = spy.mock.calls.filter((c) => c[0] === '/api/locale').length
    ;(document.body.querySelector('[data-language-pack-remove-confirm]') as HTMLElement).click()
    await flushPromises()
    expect(deletes).toEqual([{ url: '/api/languages/fr' }])
    expect(toast.success).toHaveBeenCalled()
    expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBeGreaterThan(before)
  })

  it('toasts the refusal from a language removal and releases the busy row', async () => {
    const { w } = await mountView(
      { '/api/locale': localeWithPacks([packRow('fr', '0.2.1', '0.2.1')]) },
      undefined,
      undefined,
      'fr pack not found',
    )
    await w.find('[data-pack-remove="fr"]').trigger('click')
    await flushPromises()
    ;(document.body.querySelector('[data-language-pack-remove-confirm]') as HTMLElement).click()
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('fr pack not found')
    expect(w.find('[data-pack-remove="fr"]').attributes('disabled')).toBeUndefined()
  })
})

describe('ConfigView — logs', () => {
  beforeEach(resetMocks)

  it('no longer carries the recent errors card', async () => {
    // Moved to the System tab, where the page refreshes itself: a frozen list
    // of errors in the middle of settings is never re-read. Checked here, and
    // not only in SystemView, so that a rollback would be visible.
    const { w } = await mountView({
      '/api/logs': { lines: ['WARN plugin radio unavailable'] },
    })
    expect(w.findAll('[data-log-line]')).toHaveLength(0)
    expect(w.text()).not.toContain('Dernières erreurs')
    // The table of contents no longer has an entry pointing at nothing.
    expect(w.findAll('[data-toc-link]').map((l) => l.text())).not.toContain('Dernières erreurs')
  })
})

describe('ConfigView — audio output', () => {
  beforeEach(resetMocks)

  it('sends the PUT of the chosen device, unchanged', async () => {
    const { w, puts } = await mountView()
    expect(w.findAllComponents(Select)[2]!.props('modelValue')).toBe('hw:CARD=HDMI')
    await w.find('[data-audio-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([{ url: '/api/audio-output', body: { device: 'hw:CARD=HDMI' } }])
    expect(toast.success).toHaveBeenCalledWith('OK')
  })

  it('without a saved choice, the default entry is selected and "Change" sends null', async () => {
    // No more fallback to the first device: `current: null` is a legitimate
    // state ("follow the system default"), the synthetic entry carries it.
    const { w, puts } = await mountView({
      '/api/audio-output': {
        devices: [{ name: 'hw:CARD=Headphones', description: '' }],
        current: null,
      },
    })
    expect(w.findAllComponents(Select)[2]!.props('modelValue')).toBe('__system_default__')
    await w.find('[data-audio-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([{ url: '/api/audio-output', body: { device: null } }])
  })

  it('the default entry is the first of the list', async () => {
    const { w } = await mountView()
    // The audio `Select` itself, not literally the page's first `Select` any
    // more: the update policy and cadence selects now precede it.
    const audioSelect = w.findAllComponents(Select)[2]!
    const first = audioSelect.findAllComponents(SelectItem)[0]!
    expect(first.attributes('data-audio-default')).toBeDefined()
    expect(first.text()).toBe('Par défaut (système)')
  })

  it('shows the description as primary and the technical name as secondary', async () => {
    const { w } = await mountView()
    const items = w.findAllComponents(SelectItem)
    const withDescription = items.find((i) => i.text().includes('bcm2835 Headphones'))!
    expect(withDescription.text()).toContain('hw:CARD=Headphones')
    // Without a description: the name alone, no empty secondary line.
    const withoutDescription = items.find((i) => i.props('value') === 'hw:CARD=HDMI')!
    expect(withoutDescription.text()).toBe('hw:CARD=HDMI')
  })

  it('a chosen device missing from the list stays visible', async () => {
    // Unplugged card: the current selection is appended at the end of the list
    // (name alone) rather than leaving an empty trigger.
    const { w } = await mountView({
      '/api/audio-output': {
        devices: [{ name: 'hw:CARD=Headphones', description: '' }],
        current: 'hw:CARD=USB',
      },
    })
    expect(w.findAllComponents(Select)[2]!.props('modelValue')).toBe('hw:CARD=USB')
    const values = w.findAllComponents(SelectItem).map((i) => i.props('value'))
    expect(values).toContain('hw:CARD=USB')
  })

  it('no device listed: the default entry remains usable', async () => {
    const { w, puts } = await mountView({ '/api/audio-output': { devices: [], current: null } })
    expect(w.findAllComponents(Select)[2]!.props('modelValue')).toBe('__system_default__')
    await w.find('[data-audio-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([{ url: '/api/audio-output', body: { device: null } }])
  })

  it('an unreachable /api/audio-output disables "Change"', async () => {
    // Without this, the selector would show "Par défaut (système)" as if it
    // were the real state, and "Change" would send device: null — a silent
    // reset.
    const { w } = await mountView({ '/api/audio-output': undefined })
    expect(w.find('[data-audio-change]').attributes('disabled')).toBeDefined()
  })
})

describe('ConfigView — settings', () => {
  beforeEach(resetMocks)

  it('shows the settings read from /api/settings', async () => {
    const { w } = await mountView({
      '/api/settings': {
        volume_repeat_initial_ms: 800, volume_repeat_interval_ms: 250, startup_power: 'standby',
        overlay_ms: 5000, tens_window_ms: 5000,
      },
    })
    expect((w.find('[data-hold-initial]').element as HTMLInputElement).value).toBe('800')
    expect((w.find('[data-hold-interval]').element as HTMLInputElement).value).toBe('250')
    // The startup selector reflects standby.
    const startup = w.findAllComponents(Select).find((s) => s.props('modelValue') === 'standby')
    expect(startup).toBeDefined()
  })

  it('offers "previous state" next to "on" and "standby"', async () => {
    // The three wire values, not only the labels: it is `value` that the PUT
    // sends to the core.
    const { w } = await mountView()
    const startup = w
      .findAllComponents(SelectItem)
      .filter((i) => ['on', 'standby', 'previous'].includes(String(i.props('value'))))
    expect(startup.map((i) => String(i.props('value')))).toEqual(['on', 'standby', 'previous'])
    expect(startup.map((i) => i.text())).toEqual(['allumé', 'veille', 'état précédent'])
  })

  it('saves "previous state" through a PUT of the whole block', async () => {
    const { w, puts } = await mountView()
    const startup = w.findAllComponents(Select).find((s) => s.props('modelValue') === 'on')!
    await startup.vm.$emit('update:modelValue', 'previous')
    await w.find('[data-startup-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([
      {
        url: '/api/settings',
        body: {
          volume_repeat_initial_ms: 1000, volume_repeat_interval_ms: 500, startup_power: 'previous',
          overlay_ms: 5000, tens_window_ms: 5000, seek_step_s: 10,
          cover_cache_budget_mio: 50, cover_download_max_mio: 2,
          cover_source_max_mio: 20, cover_max_edge_px: 640, cover_jpeg_quality: 85,
          cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16, cover_rendition: true,
          update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
          update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
        },
      },
    ])
  })

  it('saves startup in standby through a PUT of the whole block', async () => {
    const { w, puts } = await mountView()
    const startup = w.findAllComponents(Select).find((s) => s.props('modelValue') === 'on')!
    await startup.vm.$emit('update:modelValue', 'standby')
    await w.find('[data-startup-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([
      {
        url: '/api/settings',
        body: {
          volume_repeat_initial_ms: 1000, volume_repeat_interval_ms: 500, startup_power: 'standby',
          overlay_ms: 5000, tens_window_ms: 5000, seek_step_s: 10,
          cover_cache_budget_mio: 50, cover_download_max_mio: 2,
          cover_source_max_mio: 20, cover_max_edge_px: 640, cover_jpeg_quality: 85,
          cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16, cover_rendition: true,
          update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
          update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
        },
      },
    ])
    expect(toast.success).toHaveBeenCalledWith('OK')
  })

  it('saves the volume-hold delays as numbers', async () => {
    const { w, puts } = await mountView()
    await w.find('[data-hold-initial]').setValue('1500')
    await w.find('[data-hold-interval]').setValue('300')
    await w.find('[data-player-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([
      {
        url: '/api/settings',
        body: {
          volume_repeat_initial_ms: 1500, volume_repeat_interval_ms: 300, startup_power: 'on',
          overlay_ms: 5000, tens_window_ms: 5000, seek_step_s: 10,
          cover_cache_budget_mio: 50, cover_download_max_mio: 2,
          cover_source_max_mio: 20, cover_max_edge_px: 640, cover_jpeg_quality: 85,
          cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16, cover_rendition: true,
          update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
          update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
        },
      },
    ])
  })

  it('a refused settings PUT is reported by a toast', async () => {
    const { w } = await mountView({}, 'initial delay out of bounds (200-5000 ms)')
    await w.find('[data-player-change]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('initial delay out of bounds (200-5000 ms)')
  })

  it('an unreachable /api/settings leaves the default values', async () => {
    const { w } = await mountView({ '/api/settings': undefined })
    // Same value as the `Default` of `Settings` on the core side (state.rs): the
    // two fallbacks must stay aligned, otherwise the page briefly shows
    // something other than what the device applies.
    expect((w.find('[data-hold-initial]').element as HTMLInputElement).value).toBe('800')
  })
})

describe('ConfigView — alarms', () => {
  beforeEach(() => {
    resetMocks()
    globalThis.ResizeObserver ??= class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  })

  const ALARMS = [
    { id: 1, enabled: true, hour: 7, minute: 0, days: ['monday'], target: { kind: 'resume' }, volume: 30 },
    {
      id: 2, enabled: true, hour: 8, minute: 15, days: ['saturday', 'sunday'],
      target: { kind: 'source', name: 'radio' }, volume: 50,
      sleep_after: { minutes: 60, mode: 'fade' },
    },
  ]

  function withAlarms(over: Record<string, unknown> = {}) {
    return { '/api/settings': { ...(payloads()['/api/settings'] as object), alarms: ALARMS, ...over } }
  }

  it('the switch on a line PUTs the whole settings with only that alarm flipped', async () => {
    const { w, puts } = await mountView(withAlarms())
    await w.get('[data-alarm-enabled="2"]').trigger('click')
    await flushPromises()
    const expected = structuredClone(ALARMS)
    expected[1]!.enabled = false
    expect(puts).toEqual([
      {
        url: '/api/settings',
        body: {
          volume_repeat_initial_ms: 1000, volume_repeat_interval_ms: 500, startup_power: 'on',
          overlay_ms: 5000, tens_window_ms: 5000, seek_step_s: 10,
          cover_cache_budget_mio: 50, cover_download_max_mio: 2,
          cover_source_max_mio: 20, cover_max_edge_px: 640, cover_jpeg_quality: 85,
          cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16, cover_rendition: true,
          update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
          update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
          alarms: expected,
        },
      },
    ])
    expect(toast.success).toHaveBeenCalledWith('OK')
    expect(w.get('[data-alarm-enabled="2"]').attributes('aria-checked')).toBe('false')
    // The next write starts from the accepted list, not from the one first read.
    await w.get('[data-alarm-enabled="1"]').trigger('click')
    await flushPromises()
    expect((puts[1]!.body as { alarms: { enabled: boolean }[] }).alarms.map((a) => a.enabled))
      .toEqual([false, false])
  })

  it('a refused write is reported by a toast and leaves the switch as it was', async () => {
    const { w } = await mountView(withAlarms(), 'Two alarms share the same id')
    await w.get('[data-alarm-enabled="2"]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('Two alarms share the same id')
    expect(w.get('[data-alarm-enabled="2"]').attributes('aria-checked')).toBe('true')
  })

  it('offers the source plugins of the plugin table as targets', async () => {
    const { w } = await mountView(withAlarms())
    await w.get('[data-alarm-open="1"]').trigger('click')
    await flushPromises()
    const values = w
      .findAllComponents(SelectItem)
      .map((i) => String(i.props('value')))
      .filter((v) => v === 'resume' || v.startsWith('source:'))
    expect(values).toEqual(['resume', 'source:radio', 'source:cd'])
  })

  it('writes the alarm times with the device clock setting', async () => {
    const { w } = await mountView(withAlarms({ clock_24h: false }))
    expect(w.findAll('[data-alarm-time]').map((e) => e.text())).toEqual(['7:00 AM', '8:15 AM'])
  })
})

describe('ConfigView — overlays', () => {
  beforeEach(resetMocks)

  it('shows the two durations read from /api/settings', async () => {
    const { w } = await mountView({
      '/api/settings': {
        volume_repeat_initial_ms: 800, volume_repeat_interval_ms: 250, startup_power: 'on',
        overlay_ms: 3000, tens_window_ms: 9000,
      },
    })
    expect((w.find('[data-overlay-ms]').element as HTMLInputElement).value).toBe('3000')
    expect((w.find('[data-tens-window-ms]').element as HTMLInputElement).value).toBe('9000')
  })

  it('saves the two durations as numbers, as a whole block', async () => {
    const { w, puts } = await mountView()
    await w.find('[data-overlay-ms]').setValue('2000')
    await w.find('[data-tens-window-ms]').setValue('7000')
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    expect(puts).toEqual([
      {
        url: '/api/settings',
        body: {
          volume_repeat_initial_ms: 1000, volume_repeat_interval_ms: 500, startup_power: 'on',
          overlay_ms: 2000, tens_window_ms: 7000, seek_step_s: 10,
          cover_cache_budget_mio: 50, cover_download_max_mio: 2,
          cover_source_max_mio: 20, cover_max_edge_px: 640, cover_jpeg_quality: 85,
          cover_passthrough_max_ko: 150, cover_max_pixels_mpx: 16, cover_rendition: true,
          update_policy: 'off', update_hour: 3, update_cadence: { kind: 'daily' },
          update_prereleases: false, lock_sound: 'a', lock_sound_volume: 2,
        },
      },
    ])
    expect(toast.success).toHaveBeenCalledWith('OK')
  })

  it('an out-of-bounds PUT is reported by a toast', async () => {
    const { w } = await mountView({}, 'overlay out of bounds (1000-15000 ms)')
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('overlay out of bounds (1000-15000 ms)')
  })
})

describe('ConfigView — seek', () => {
  beforeEach(resetMocks)

  it('sends the seek step', async () => {
    const { w, puts } = await mountView()
    await w.find('[data-seek-step-s]').setValue('30')
    await w.find('[data-player-change]').trigger('click')
    await flushPromises()
    const sentBody = puts[0]!.body as { seek_step_s: number }
    expect(sentBody.seek_step_s).toBe(30)
  })
})

describe('ConfigView — state of a starting plugin', () => {
  beforeEach(resetMocks)

  it('says "starting" and not "stalled" for a plugin that was just re-enabled', async () => {
    // The defect reported in use: "stalled" means faulty, and showing it during
    // a normal startup accuses a perfectly healthy binary.
    const { w } = await mountView({
      '/api/status': {
        plugins: [{ name: 'mpd', kind: 'unknown', connected: false, admin: false, starting: true }],
        active_source: 'radio',
      } as unknown,
    })
    expect(w.find('[data-plugin-state]').text()).toBe('démarrage')
  })

  it('says "stalled" once the delay has passed', async () => {
    // The control: without it, "always starting" would pass too.
    const { w } = await mountView({
      '/api/status': {
        plugins: [{ name: 'mpd', kind: 'unknown', connected: false, admin: false, stalled: true }],
        active_source: 'radio',
      } as unknown,
    })
    expect(w.find('[data-plugin-state]').text()).toBe('figé')
  })
})

describe('ConfigView — covers', () => {
  beforeEach(resetMocks)

  it('the source cap is never greyed out, the switch does not touch it', async () => {
    // The layout carries a real distinction: this cap applies whether the
    // re-encoding is active or not, and it is the only guard left when the
    // switch is unchecked. Greying it out with the others would be the most
    // costly lie of this card.
    const { w } = await mountView()
    expect(w.find('[data-cover-source-max]').attributes('disabled')).toBeUndefined()

    await w.find('[data-cover-rendition]').trigger('click')
    await flushPromises()
    expect(w.find('[data-cover-source-max]').attributes('disabled')).toBeUndefined()
  })

  it('unchecking the switch greys out the four rendition settings', async () => {
    const { w } = await mountView()
    const fields = [
      '[data-cover-max-edge]',
      '[data-cover-jpeg-quality]',
      '[data-cover-passthrough-max]',
      '[data-cover-max-pixels]',
    ]
    for (const c of fields) expect(w.find(c).attributes('disabled')).toBeUndefined()

    await w.find('[data-cover-rendition]').trigger('click')
    await flushPromises()
    for (const c of fields) {
      expect(w.find(c).attributes('disabled')).toBeDefined()
    }
    // The whole group is announced inactive, once, rather than field by field:
    // that is what a screen reader must hear.
    expect(w.find('[data-cover-rendition-group]').attributes('aria-disabled')).toBe('true')
  })

  it('a greyed-out setting keeps its value and goes back in the PUT', async () => {
    // **Greyed out, not emptied.** Without this property, unchecking then
    // saving would drop the four fields back to the core defaults (the struct
    // is `serde(default)`), i.e. silently lose a setting still shown on
    // screen — and re-checking the switch would not find what had been set.
    const { w, puts } = await mountView()
    await w.find('[data-cover-max-edge]').setValue('800')
    await w.find('[data-cover-rendition]').trigger('click')
    await flushPromises()

    await w.find('[data-cover-change]').trigger('click')
    await flushPromises()
    const body = puts[0]!.body as { cover_rendition: boolean; cover_max_edge_px: number }
    expect(body.cover_rendition).toBe(false)
    expect(body.cover_max_edge_px).toBe(800)
  })

  it('sends the six settings as numbers, never as strings', async () => {
    // Vue's `<input type="number">` yields **strings**: without the
    // `Number(...)` calls in `saveSettings`, the core would receive `"800"` and
    // refuse the whole block with a message about a field the user never
    // touched.
    const { w, puts } = await mountView()
    await w.find('[data-cover-source-max]').setValue('12')
    await w.find('[data-cover-max-edge]').setValue('800')
    await w.find('[data-cover-jpeg-quality]').setValue('70')
    await w.find('[data-cover-passthrough-max]').setValue('256')
    await w.find('[data-cover-max-pixels]').setValue('24')
    await w.find('[data-cover-change]').trigger('click')
    await flushPromises()
    expect(puts[0]!.body).toMatchObject({
      cover_source_max_mio: 12,
      cover_max_edge_px: 800,
      cover_jpeg_quality: 70,
      cover_passthrough_max_ko: 256,
      cover_max_pixels_mpx: 24,
    })
  })

  it('sends the memory budget and the download cap as numbers, never as strings', async () => {
    // Same defect as above (IMPORTANT 3 of the review), on the two fields
    // this task adds: `Input`'s native `v-model` has no `.number` modifier,
    // so an edited field is a string here. Uncast, it fails the core's `u32`
    // deserialization and refuses the *whole* PUT, not just these two
    // fields — the first time a user touches either box.
    const { w, puts } = await mountView()
    await w.find('[data-cover-cache-budget]').setValue('64')
    await w.find('[data-cover-download-max]').setValue('5')
    await w.find('[data-cover-change]').trigger('click')
    await flushPromises()
    expect(puts[0]!.body).toMatchObject({
      cover_cache_budget_mio: 64,
      cover_download_max_mio: 5,
    })
  })

  it('estimates a floor and a typical count from the budget', async () => {
    // Defaults: 50 MiB budget, 2 MiB download cap, 150 KiB pass-through
    // threshold, 640 px / q85 (98 KiB predicted). The entry cost is the max
    // of the predicted weight and the threshold, i.e. 150 KiB: a cover light
    // enough to pass untouched can still weigh up to the threshold.
    // floor = 50 MiB / (2 MiB + 150 KiB) = 23 (worst case: every cover from
    // the internet, paying its download and its entry cost).
    // typical = 50 MiB / 150 KiB = 341, clamped to 256 by MAX_CACHE_ENTRIES:
    // at the product's own defaults, the byte budget stops being the
    // limiting factor and the entry-count belt takes over.
    const { w } = await mountView()
    expect(w.find('[data-cover-cache-estimate]').text()).toBe(
      "Avec 50 Mio de budget, un plafond de 2 Mio et des entrées d'au plus 150 Kio : " +
        'au moins 23 pochettes, environ 256 pour une bibliothèque locale.',
    )
  })

  it('shows the predicted weight of a thumbnail, from the edge and the quality', async () => {
    // The figure the owner could never work out from the two settings alone.
    // Named production change this guards: wiring the line to the threshold
    // (what the removed ceiling used to do) instead of the weight model.
    const { w } = await mountView()
    expect(w.find('[data-cover-predicted-weight]').text()).toContain('98')

    await w.find('[data-cover-max-edge]').setValue('320')
    await flushPromises()
    // 320 px is a quarter of the pixels of 640 px, hence a quarter of the
    // weight: 98 / 4 = 24.5, which rounds up to 25.
    expect(w.find('[data-cover-predicted-weight]').text()).toContain('25')
  })

  it('hides the predicted weight rather than announcing zero', async () => {
    // Clearing a box to retype it is an ordinary keystroke, and `Number('')`
    // is `0`. "A thumbnail weighs about 0 KiB" would be false and alarming.
    const { w } = await mountView()
    await w.find('[data-cover-max-edge]').setValue('')
    await flushPromises()
    expect(w.find('[data-cover-predicted-weight]').exists()).toBe(false)
  })

  it('divides the budget by the entry cost, not by the predicted weight', async () => {
    // The arithmetic lie this test forbids: announcing a 98 KiB predicted
    // weight and then dividing 50 MiB by 98 KiB, which would read 522 --
    // when a cover light enough to pass untouched can weigh up to the
    // 150 KiB threshold.
    //
    // And the expected figure is 256, not 341: 51200 / 150 = 341, but
    // `coverTypicalEstimate` takes the `min` with `MAX_CACHE_ENTRIES`. At the
    // product's own defaults the budget stops being the limiting factor and
    // the belt does. Expecting 341 here would be expecting that `min` to
    // disappear, which would make the estimate dishonest.
    const { w } = await mountView()
    const text = w.find('[data-cover-cache-estimate]').text()
    expect(text).toContain('256')
    expect(text).not.toContain('522')
  })

  it('names its inputs in the estimate, so nothing has to be guessed', async () => {
    // The direct answer to "what influences this".
    const { w } = await mountView()
    const text = w.find('[data-cover-cache-estimate]').text()
    // The whole sentence, as the neighbouring test asserts it. Piecemeal
    // `toContain` calls could not fail here: "256" contains "2", so the
    // assertion on the download ceiling passed on the estimate's own count.
    expect(text).toBe(
      "Avec 50 Mio de budget, un plafond de 2 Mio et des entrées d'au plus 150 Kio : au moins 23 pochettes, environ 256 pour une bibliothèque locale.",
    )
  })

  it('follows the quality into the estimate, which the old ceiling never did', async () => {
    // Under the removed ceiling, changing the quality never moved the
    // estimate an inch: it divided by a declared ceiling. This is the defect
    // this test keeps from coming back.
    //
    // It cannot be shown at the defaults, and this test used to move the
    // *edge* while claiming to move the quality: the entry cost is
    // `max(predicted, threshold)`, and at 640 px the prediction stays between
    // 72 and 120 KiB, under the 150 KiB threshold, at every quality the page
    // allows. The estimate is right not to move there. So the threshold is
    // lowered until the prediction is what the budget is divided by, and the
    // budget lowered until the `MAX_CACHE_ENTRIES` clamp is not what answers.
    const { w } = await mountView()
    await w.find('[data-cover-passthrough-max]').setValue('16')
    await w.find('[data-cover-cache-budget]').setValue('8')
    await flushPromises()
    const before = w.find('[data-cover-cache-estimate]').text()
    expect(before).toContain('98') // 0.245 x 640^2 at the default q85, in KiB
    await w.find('[data-cover-jpeg-quality]').setValue('90')
    await flushPromises()
    const after = w.find('[data-cover-cache-estimate]').text()
    expect(after).not.toBe(before)
    expect(after).toContain('120') // 0.3 x 640^2, in KiB
  })

  it('drops the per-cover figure when re-encoding is off', async () => {
    // Re-encoding off means no thumbnail is produced at all: a local cover's
    // cost falls to zero, so the "typical" formula would divide by zero.
    // Printing "about 256" (the core's internal MAX_CACHE_ENTRIES, which
    // this case would otherwise reduce to) would expose a constant the user
    // has no way to interpret. The floor is unaffected by the switch — a
    // network cover with no rendition still costs its downloaded bytes —
    // and becomes 50 / 2 = 25 now that the thumbnail no longer adds to the
    // per-entry cost.
    const { w } = await mountView()
    await w.find('[data-cover-rendition]').trigger('click')
    await flushPromises()
    const text = w.find('[data-cover-cache-estimate]').text()
    expect(text).not.toContain('256')
    expect(text).toBe('Au moins 25 pochettes ; le cache en garde quelques centaines au plus.')
  })

  it('keeps the two-figure wording while the pass-through threshold is being retyped', async () => {
    // The ceiling this test named is gone; the box being retyped mid-keystroke
    // is now the pass-through threshold. Clearing a number input to retype it
    // is an ordinary keystroke, and it used to make `Number('') || 0` collapse
    // to zero — the same value the switch being off produces. The page then
    // announced "re-encoding is off" with the switch visibly on, which is
    // simply a false statement about the appliance.
    //
    // Named production change this guards: testing `coverEntryBytes <= 0`
    // instead of `settings.cover_rendition` to choose the sentence.
    const { w } = await mountView()
    await w.find('[data-cover-passthrough-max]').setValue('')
    await flushPromises()
    const text = w.find('[data-cover-cache-estimate]').text()
    expect(text).toContain('pour une bibliothèque locale')
    expect(text).not.toContain('quelques centaines au plus')
  })

  it('never announces a floor of zero covers', async () => {
    // 8 MiB of budget, a 20 MiB download cap and a 2048 KiB pass-through
    // threshold (the field's own ceiling) floor to `Math.floor(8 / 22)` = 0,
    // and the page read "at least 0 covers" — alarming and false.
    // `evict_to_budget` protects the entry its caller just inserted, so one
    // cover is what the core actually guarantees however badly the boxes are
    // set.
    //
    // Named production change this guards: dropping the `Math.max(1, …)` in
    // `coverFloorEstimate`.
    const { w } = await mountView()
    await w.find('[data-cover-cache-budget]').setValue('8')
    await w.find('[data-cover-download-max]').setValue('20')
    await w.find('[data-cover-passthrough-max]').setValue('2048')
    await flushPromises()
    expect(w.find('[data-cover-cache-estimate]').text()).toContain('au moins 1 pochettes')
  })
})

// Fix round 1 (F2 of the review): the unplanned card and the whole update
// wiring — the POSTs, the polling, the unmount cleanup, and the
// policy/hour/cadence controls — arrived with zero behavioural coverage.
// `/api/update` GETs are read from `table`, exactly like `/api/i18n` is
// swapped mid-test elsewhere in this file, so the worker's asynchronous
// `busy` can be simulated without a real core.
describe('ConfigView — update', () => {
  beforeEach(resetMocks)

  function updatePayload(busy: string | null, components: unknown[] = []) {
    return {
      outcome: { kind: 'ok' },
      release_version: null,
      release_url: null,
      last_check_unix_s: null,
      components,
      busy,
      last_rollback: null,
    }
  }

  // Wiring, not behaviour (`SourcesDialog.test.ts` has the behaviour): the
  // card's `sources` event must open the dialog, and the dialog must read the
  // list when it opens. Deleting either the `@sources` handler or the `:open`
  // binding in the view leaves the card and the dialog each green alone.
  it('opens the sources dialog from the update card, and the dialog reads the list', async () => {
    const { w, spy } = await mountView({ '/api/update/sources': [] } as Partial<Payloads>)
    expect(document.body.querySelector('[data-sources-dialog]')).toBeNull()
    await w.find('[data-update-sources]').trigger('click')
    await flushPromises()
    expect(document.body.querySelector('[data-sources-dialog]')).not.toBeNull()
    expect(spy.mock.calls.map((c) => c[0])).toContain('/api/update/sources')
  })

  it('sends a check with no body', async () => {
    const { w, posts } = await mountView()
    await w.find('[data-update-check]').trigger('click')
    await flushPromises()
    expect(posts).toEqual([{ url: '/api/update/check', body: undefined }])
  })

  // F1: the route answers 202 on enqueue only; `busy` is set afterwards by
  // the worker. This is the fixture for exactly that race — the first GET
  // after the POST still shows the pre-gesture, idle state — and it fails
  // against the version of `onUpdateCheck` this fix round replaces (that
  // version never armed the poll at all when this happened).
  it('keeps polling even when the read right after the POST still shows idle', async () => {
    vi.useFakeTimers()
    try {
      const { w, table } = await mountView()
      // `table['/api/update']` stays at its idle default through the click:
      // this is the race, made deterministic instead of hoped for.
      await w.find('[data-update-check]').trigger('click')
      await flushPromises()
      expect(w.find('[data-update-busy]').exists()).toBe(false)

      // The worker catches up one tick later; the poll must still be armed
      // to notice, even though the snapshot right after the POST saw nothing.
      ;(table as Record<string, unknown>)['/api/update'] = updatePayload('Checking…')
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.get('[data-update-busy]').text()).toBe('Checking…')
    } finally {
      vi.useRealTimers()
    }
  })

  it('polls every two seconds while busy, and stops on its own once busy clears', async () => {
    // Plain fake timers, not `shouldAdvanceTime`: with it, simulated time also
    // follows the wall clock, so how much of it passes between two assertions
    // depends on how fast the machine runs the test. CI on main failed this
    // once, "expected 4 to be 3" — one GET more than the 6 s the test advances
    // can explain — and the same commit passed on re-run. Here time moves only
    // when the test says. The same change applies to every test of this file.
    vi.useFakeTimers()
    try {
      const { w, spy, table } = await mountView()
      ;(table as Record<string, unknown>)['/api/update'] = updatePayload('Checking…')
      await w.find('[data-update-check]').trigger('click')
      await flushPromises()
      expect(w.get('[data-update-busy]').text()).toBe('Checking…')

      ;(table as Record<string, unknown>)['/api/update'] = updatePayload(null)
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.find('[data-update-busy]').exists()).toBe(false)
      const callsAfterStop = spy.mock.calls.filter((c) => c[0] === '/api/update').length

      // Proof the poll actually stopped rather than merely reading `null`
      // once: no further `/api/update` GET after two more intervals.
      await vi.advanceTimersByTimeAsync(4000)
      expect(spy.mock.calls.filter((c) => c[0] === '/api/update').length).toBe(callsAfterStop)
    } finally {
      vi.useRealTimers()
    }
  })

  it('stops polling when the view unmounts', async () => {
    vi.useFakeTimers()
    try {
      const { w, spy, table } = await mountView()
      ;(table as Record<string, unknown>)['/api/update'] = updatePayload('Checking…')
      await w.find('[data-update-check]').trigger('click')
      await flushPromises()
      w.unmount()
      const before = spy.mock.calls.filter((c) => c[0] === '/api/update').length
      await vi.advanceTimersByTimeAsync(10_000)
      expect(spy.mock.calls.filter((c) => c[0] === '/api/update').length).toBe(before)
    } finally {
      vi.useRealTimers()
    }
  })

  it('a refused check is reported by a toast', async () => {
    const { w } = await mountView({}, undefined, 'already busy')
    await w.find('[data-update-check]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('already busy')
  })

  it('confirms an install through the dialog with exactly the checked components', async () => {
    const { w, posts } = await mountView({
      '/api/update': updatePayload(null, [
        {
          name: 'core', kind: 'core', declared: true, binary_present: true,
          installed: '0.2.0', offered: '0.3.0', availability: 'update_available',
        },
      ]),
    })
    await w.find('[data-update-install]').trigger('click')
    await flushPromises()
    document.body.querySelector<HTMLButtonElement>('[data-update-confirm]')!.click()
    await flushPromises()
    expect(posts).toEqual([{ url: '/api/update/install', body: { components: ['core'] } }])
  })

  it('the policy select writes into the whole-block settings PUT', async () => {
    const { w, puts } = await mountView()
    const policySelect = w.findAllComponents(Select)[0]!
    await policySelect.vm.$emit('update:modelValue', 'check')
    await w.find('[data-update-save]').trigger('click')
    await flushPromises()
    expect(puts).toHaveLength(1)
    expect((puts[0]!.body as Record<string, unknown>).update_policy).toBe('check')
  })

  it('the prerelease switch starts from what the core served, and its flip reaches the PUT', async () => {
    // Both halves matter and they fail differently. A switch that ignored the
    // served value would show `false` on a device that had asked for
    // prereleases — and the operator would tick it again, sending `true` to a
    // core that already held `true`, i.e. a setting that looks unsaveable. A
    // flip that never reached the body would be the opposite lie: the page
    // shows the new position and the device keeps the old channel.
    const { w, puts } = await mountView({
      '/api/settings': { update_policy: 'off', update_hour: 3, update_prereleases: true },
    })
    expect(w.find('[data-update-prereleases]').attributes('aria-checked')).toBe('true')

    await w.find('[data-update-prereleases]').trigger('click')
    await w.find('[data-update-save]').trigger('click')
    await flushPromises()
    expect((puts[0]!.body as Record<string, unknown>).update_prereleases).toBe(false)
  })

  it('casts the update hour to a number before sending it', async () => {
    const { w, puts } = await mountView()
    await w.find('[data-update-hour]').setValue('7')
    await w.find('[data-update-save]').trigger('click')
    await flushPromises()
    expect((puts[0]!.body as Record<string, unknown>).update_hour).toBe(7)
  })

  it('the day select appears only for a weekly cadence, and switching back to daily drops the day', async () => {
    const { w, puts } = await mountView()
    expect(w.find('[data-update-cadence-day]').exists()).toBe(false)

    const cadenceSelect = w.findAllComponents(Select)[1]!
    await cadenceSelect.vm.$emit('update:modelValue', 'weekly')
    await flushPromises()
    expect(w.find('[data-update-cadence-day]').exists()).toBe(true)

    const daySelect = w.findAllComponents(Select)[2]!
    await daySelect.vm.$emit('update:modelValue', 'wednesday')
    await w.find('[data-update-save]').trigger('click')
    await flushPromises()
    expect((puts[0]!.body as Record<string, unknown>).update_cadence).toEqual({
      kind: 'weekly', day: 'wednesday',
    })

    // Switching back to daily: the day is dropped, not carried as dead weight.
    await cadenceSelect.vm.$emit('update:modelValue', 'daily')
    await flushPromises()
    expect(w.find('[data-update-cadence-day]').exists()).toBe(false)
    await w.find('[data-update-save]').trigger('click')
    await flushPromises()
    expect((puts[1]!.body as Record<string, unknown>).update_cadence).toEqual({ kind: 'daily' })
  })

  it('the policy and cadence triggers follow a language change, like every other dropdown', async () => {
    // Same regression class as `e01400b`: `SelectItemText` reads an option's
    // text once at mount and never again, so a trigger label must come from
    // a `computed` re-read live, not from the option that mounted first.
    const { w, table } = await mountView()
    expect(w.get('[data-update-policy]').text()).toContain('Désactivées')
    expect(w.get('[data-update-cadence]').text()).toContain('Quotidienne')

    ;(table as Record<string, unknown>)['/api/i18n'] = {
      ...CATALOGUE,
      update_policy_off: 'off (en)',
      update_cadence_daily: 'daily (en)',
    }
    await w.findAllComponents(Select)[3]!.vm.$emit('update:modelValue', 'en')
    await w.find('[data-display-change]').trigger('click')
    await flushPromises()

    expect(w.get('[data-update-policy]').text()).toContain('off (en)')
    expect(w.get('[data-update-cadence]').text()).toContain('daily (en)')
  })
})

// Fix round 2 of the review: after a language gesture is accepted, nothing
// ever told the card to look at `/api/locale` again once the enqueue round
// trip itself finished — `pollUpdateWhileBusy` does not help here, because
// `Job::RemoveLanguage` never sets the server's `busy` field at all, and
// `Job::InstallLanguage` only sets it for the brief `check()` ahead of the
// download. So the row could keep offering "Install" long after the worker
// had actually finished. `pollLanguageWhileBusy` closes that: it watches
// `/api/locale` itself against a completion predicate for the specific
// gesture in flight, bounded by a hard ceiling either way. Same `table`
// mutation trick as the update-poll tests above.
describe('ConfigView — language pack polling', () => {
  beforeEach(resetMocks)

  it('keeps the row busy and disabled, then updates it once the pack has actually landed', async () => {
    vi.useFakeTimers()
    try {
      const { w, table } = await mountView({
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      })
      await openAddLanguage(w)
      inDialog('[data-pack-install="de"]')!.click()
      await flushPromises()
      // Right after the enqueue: the worker has not touched the pack yet,
      // so `/api/locale` (read once by `loadAll`) still shows it
      // uninstalled — but the row must not look idle, or the operator has
      // no idea anything is happening.
      expect(inDialog<HTMLButtonElement>('[data-pack-install="de"]')!.disabled).toBe(true)
      expect(inDialog('[data-pack-busy]')!.textContent).toContain('Installation de')

      // The worker catches up one tick later.
      ;(table as Record<string, unknown>)['/api/locale'] =
        localeWithPacks([packRow('de', '0.2.1', '0.2.1')])
      await vi.advanceTimersByTimeAsync(2000)

      expect(inDialog('[data-pack-busy]')).toBeNull()
      expect(inDialog('[data-pack-install="de"]')).toBeNull()
      expect(w.get('[data-pack-remove="de"]').attributes('disabled')).toBeUndefined()
    } finally {
      vi.useRealTimers()
    }
  })

  it('stops polling on its own once the row settles, proven by silence afterwards', async () => {
    vi.useFakeTimers()
    try {
      const { w, spy, table } = await mountView({
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      })
      await openAddLanguage(w)
      inDialog('[data-pack-install="de"]')!.click()
      await flushPromises()
      // Still busy right after the click: a mutant that clears `packBusy`
      // as soon as the enqueue resolves (round 1's own shape, before this
      // fix) would already have nothing left to settle here, and the
      // "silence afterwards" proof below would hold vacuously.
      expect(inDialog('[data-pack-busy]')!.textContent).toContain('Installation de')
      const callsRightAfterClick = spy.mock.calls.filter((c) => c[0] === '/api/locale').length

      ;(table as Record<string, unknown>)['/api/locale'] =
        localeWithPacks([packRow('de', '0.2.1', '0.2.1')])
      await vi.advanceTimersByTimeAsync(2000)
      expect(inDialog('[data-pack-busy]')).toBeNull()
      const callsAfterSettle = spy.mock.calls.filter((c) => c[0] === '/api/locale').length
      // The row went from busy to settled only because the poll actually
      // asked again and saw the change — not because it was never busy to
      // begin with.
      expect(callsAfterSettle).toBeGreaterThan(callsRightAfterClick)

      // Proof the poll actually stopped rather than merely reading the
      // settled state once: no further `/api/locale` GET after ten more
      // seconds, well past a single interval.
      await vi.advanceTimersByTimeAsync(10_000)
      expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBe(callsAfterSettle)
    } finally {
      vi.useRealTimers()
    }
  })

  it('gives up at its own ceiling if the pack never appears installed, releasing the row', async () => {
    vi.useFakeTimers()
    try {
      // `table['/api/locale']` never changes: the job never lands, from
      // this page's point of view.
      const { w, spy } = await mountView({
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      })
      await openAddLanguage(w)
      inDialog('[data-pack-install="de"]')!.click()
      await flushPromises()
      expect(inDialog('[data-pack-busy]')!.textContent).toContain('Installation de')

      // Ten ticks at 2 s (the poll's own ceiling) — bounded, not indefinite.
      await vi.advanceTimersByTimeAsync(20_000)
      expect(inDialog('[data-pack-busy]')).toBeNull()
      expect(inDialog<HTMLButtonElement>('[data-pack-install="de"]')!.disabled).toBe(false)
      const callsAtCeiling = spy.mock.calls.filter((c) => c[0] === '/api/locale').length

      // And it really has stopped, not merely gone quiet for one interval.
      await vi.advanceTimersByTimeAsync(10_000)
      expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBe(callsAtCeiling)
    } finally {
      vi.useRealTimers()
    }
  })

  // H6: an install begins with a whole check, and one silent source holds
  // that check for twenty seconds before any pack is fetched — so the poll
  // used to give up at its 20 s ceiling with the job still running, and
  // Install looked like it did nothing. While the worker says it is busy the
  // poll goes on; once it lands, the row settles. And it is still bounded:
  // a job that stays busy for ever releases the row at the busy ceiling.
  // **[MUTATION]** drop the busy ceiling (always 10 ticks): red on "still
  // busy at 30 s".
  it('keeps polling while the worker is busy, past the idle ceiling, and settles when the pack lands', async () => {
    vi.useFakeTimers()
    try {
      const { w, table } = await mountView({
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      })
      await openAddLanguage(w)
      ;(table as Record<string, unknown>)['/api/update'] = {
        ...(freshUpdate() as object), busy: 'Recherche de mises à jour…',
      }
      inDialog('[data-pack-install="de"]')!.click()
      await flushPromises()

      await vi.advanceTimersByTimeAsync(30_000)
      expect(inDialog('[data-pack-busy]')!.textContent).toContain('Installation de')

      ;(table as Record<string, unknown>)['/api/locale'] = localeWithPacks([packRow('de', '0.2.1', '0.2.1')])
      ;(table as Record<string, unknown>)['/api/update'] = freshUpdate()
      await vi.advanceTimersByTimeAsync(2000)
      expect(inDialog('[data-pack-busy]')).toBeNull()
    } finally {
      vi.useRealTimers()
    }
  })

  it('releases the row at the busy ceiling when the worker never stops being busy', async () => {
    vi.useFakeTimers()
    try {
      const { w, table, spy } = await mountView({
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      })
      await openAddLanguage(w)
      ;(table as Record<string, unknown>)['/api/update'] = {
        ...(freshUpdate() as object), busy: 'Recherche de mises à jour…',
      }
      inDialog('[data-pack-install="de"]')!.click()
      await flushPromises()
      await vi.advanceTimersByTimeAsync(298_000)
      expect(inDialog('[data-pack-busy]')).not.toBeNull()
      await vi.advanceTimersByTimeAsync(2000)
      expect(inDialog('[data-pack-busy]')).toBeNull()
      const atCeiling = spy.mock.calls.filter((c) => c[0] === '/api/locale').length
      await vi.advanceTimersByTimeAsync(10_000)
      expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBe(atCeiling)
    } finally {
      vi.useRealTimers()
    }
  })

  // Fix round 3 (F4 of the review): `LanguagePacksRow`'s "Update" button
  // calls the same `installLanguage` as "Install", producing the same
  // `busy.action === 'install'` — but a row only ever offers Update when
  // `installed` is already non-null, so a settling rule of plain
  // `installed !== null` (round 2's own shape) was satisfied on the very
  // first poll read, before the reinstall had landed at all. Nothing in
  // the round-2 suite exercised `data-pack-update`, which is exactly how
  // this got through: the two fresh-install/remove tests above cannot see
  // a defect that only a row already installed can expose.
  it('polls after an Update too, not settling until the version actually moves', async () => {
    vi.useFakeTimers()
    try {
      const { w, table } = await mountView({
        '/api/locale': localeWithPacks([packRow('es', '0.2.0', '0.2.1')]),
      })
      await w.find('[data-pack-update="es"]').trigger('click')
      await flushPromises()
      // The row is already `installed: '0.2.0'` (that is what makes Update
      // available at all) — the old rule would already call this settled.
      expect(w.get('[data-pack-busy]').text()).toContain('Installation de')
      expect(w.find('[data-pack-update="es"]').attributes('disabled')).toBeDefined()

      // One tick where the table still reports the *old* version: the
      // worker has not finished the reinstall yet. Must still be busy.
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.get('[data-pack-busy]').text()).toContain('Installation de')

      // Now the version actually moves.
      ;(table as Record<string, unknown>)['/api/locale'] =
        localeWithPacks([packRow('es', '0.2.1', '0.2.1')])
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.find('[data-pack-busy]').exists()).toBe(false)
      expect(w.find('[data-pack-update="es"]').exists()).toBe(false)
    } finally {
      vi.useRealTimers()
    }
  })

  it('polls after a removal too, using the same busy-row contract', async () => {
    vi.useFakeTimers()
    try {
      const { w, table } = await mountView({
        '/api/locale': localeWithPacks([packRow('fr', '0.2.1', '0.2.1')]),
      })
      await w.find('[data-pack-remove="fr"]').trigger('click')
      await flushPromises()
      ;(document.body.querySelector('[data-language-pack-remove-confirm]') as HTMLElement).click()
      await flushPromises()
      expect(w.get('[data-pack-busy]').text()).toContain('Retrait de')

      // The pack is gone, and no longer offered either: `language_pack_rows`
      // then has nothing left to say about it, so the row itself disappears
      // — not `installed: null`, which `localeWithPacks`'s own filter would
      // still render as an install offer.
      ;(table as Record<string, unknown>)['/api/locale'] = localeWithPacks([])
      await vi.advanceTimersByTimeAsync(2000)

      expect(w.find('[data-language-packs]').exists()).toBe(false)
    } finally {
      vi.useRealTimers()
    }
  })

  it('stops polling when the view unmounts', async () => {
    vi.useFakeTimers()
    try {
      const { w, spy } = await mountView({
        '/api/locale': localeWithPacks([packRow('de', null, '0.2.1')]),
        '/api/update': freshUpdate(),
      })
      await openAddLanguage(w)
      inDialog('[data-pack-install="de"]')!.click()
      await flushPromises()
      w.unmount()
      const before = spy.mock.calls.filter((c) => c[0] === '/api/locale').length
      await vi.advanceTimersByTimeAsync(20_000)
      expect(spy.mock.calls.filter((c) => c[0] === '/api/locale').length).toBe(before)
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('ConfigView — a language from several packs', () => {
  const OFFICIAL = 'ritornello-lang-fr'
  const THIRD = 'ritornello-xlang-fr-0123456789ab'

  function frTwoPacks(extra: Partial<LanguagePackRow> = {}): LanguagePackRow {
    return packRow('fr', '0.2.1', '0.2.1', {
      packs: [
        { id: OFFICIAL, source: null, installed: '0.2.1', offered: '0.2.1' },
        { id: THIRD, source: 'someone/fr-extra', installed: '1.0.0', offered: '1.0.0' },
      ],
      overlaps: [{ module: 'core', packs: [THIRD, OFFICIAL], active: THIRD }],
      ...extra,
    })
  }

  const localeGets = (spy: ReturnType<typeof vi.fn>) =>
    spy.mock.calls.filter(([url, init]) => url === '/api/locale' && !(init as RequestInit | undefined)?.method).length

  function overlapSelect(w: VueWrapper) {
    return w.findAllComponents(Select).find((s) => s.props('modelValue') === THIRD
      || s.props('modelValue') === OFFICIAL)!
  }

  it('writes the preference from the select, then reads /api/locale again and shows who speaks', async () => {
    const { w, spy, puts, table } = await mountView({ '/api/locale': localeWithPacks([frTwoPacks()]) })
    expect(w.get('[data-pack-preference="core"]').text()).toBe('Depuis someone/fr-extra')
    const before = localeGets(spy)

    ;(table as Record<string, unknown>)['/api/locale'] = localeWithPacks([
      frTwoPacks({ overlaps: [{ module: 'core', packs: [OFFICIAL, THIRD], active: OFFICIAL }] }),
    ])
    await overlapSelect(w).vm.$emit('update:modelValue', OFFICIAL)
    await flushPromises()

    expect(puts).toEqual([{ url: '/api/languages/fr/preference', body: { module: 'core', pack: OFFICIAL } }])
    expect(localeGets(spy)).toBe(before + 1)
    expect(w.get('[data-pack-preference="core"]').text()).toBe('Ritornello (greffon officiel)')
    expect(w.find('[data-pack-preference-error]').exists()).toBe(false)
  })

  it("shows the route's own refusal next to the select, and the select goes back to what speaks", async () => {
    const { w } = await mountView(
      { '/api/locale': localeWithPacks([frTwoPacks()]) },
      'This pack does not carry that module.',
    )
    await overlapSelect(w).vm.$emit('update:modelValue', OFFICIAL)
    await flushPromises()
    expect(w.get('[data-pack-overlap="core"] [data-pack-preference-error]').text())
      .toBe('This pack does not carry that module.')
    expect(w.get('[data-pack-preference="core"]').text()).toBe('Depuis someone/fr-extra')
  })

  it('shows no overlap block when the core reports none', async () => {
    const { w } = await mountView({ '/api/locale': localeWithPacks([frTwoPacks({ overlaps: [] })]) })
    expect(w.find('[data-pack-overlaps]').exists()).toBe(false)
  })

  it("Update, offered for a third party's news alone, posts the language's one gesture", async () => {
    const row = frTwoPacks({
      overlaps: [],
      update_available: true,
      packs: [
        { id: OFFICIAL, source: null, installed: '0.2.1', offered: '0.2.1' },
        { id: THIRD, source: 'someone/fr-extra', installed: '1.0.0', offered: '1.1.0' },
      ],
    })
    const { w, posts } = await mountView({ '/api/locale': localeWithPacks([row]) })
    await w.get('[data-pack-update="fr"]').trigger('click')
    await flushPromises()
    expect(posts.map((p) => p.url)).toContain('/api/languages/fr')
  })

  // H2, from the click: an installed language a source offers a new pack
  // for shows Install, and Install is the language's one gesture.
  it("Install, offered for a source's pack of an installed language, posts the language's one gesture", async () => {
    const row = frTwoPacks({
      overlaps: [],
      install_available: true,
      packs: [
        { id: OFFICIAL, source: null, installed: '0.2.1', offered: '0.2.1' },
        { id: THIRD, source: 'someone/fr-extra', installed: null, offered: '1.0.0' },
      ],
    })
    const { w, posts } = await mountView({ '/api/locale': localeWithPacks([row]) })
    expect(w.find('[data-pack-update="fr"]').exists()).toBe(false)
    await w.get('[data-pack-install="fr"]').trigger('click')
    await flushPromises()
    expect(posts.map((p) => p.url)).toContain('/api/languages/fr')
  })

  it("keeps a language whose only installed pack is a third party's on the card", async () => {
    const row = packRow('fr', null, '0.2.1', {
      packs: [
        { id: OFFICIAL, source: null, installed: null, offered: '0.2.1' },
        { id: THIRD, source: 'someone/fr-extra', installed: '1.0.0', offered: '1.0.0' },
      ],
    })
    const { w } = await mountView({ '/api/locale': localeWithPacks([row]) })
    expect(w.find('[data-pack-remove="fr"]').exists()).toBe(true)
  })

  const confirmText = () =>
    document.body.querySelector('[data-language-pack-remove-dialog]')?.textContent ?? ''

  // Remove retires every pack of the language: the owner must read that
  // before confirming.
  it('names every pack and its source in the Remove confirmation when several are installed', async () => {
    const { w, deletes } = await mountView({ '/api/locale': localeWithPacks([frTwoPacks({ overlaps: [] })]) })
    await w.find('[data-pack-remove="fr"]').trigger('click')
    await flushPromises()
    expect(confirmText()).toContain('Retirer tous les greffons')
    expect(confirmText()).toContain('Ritornello (greffon officiel), Depuis someone/fr-extra')
    expect(deletes).toEqual([])
  })

  it('keeps the plain sentence for a language with its official pack alone', async () => {
    const { w } = await mountView({ '/api/locale': localeWithPacks([packRow('fr', '0.2.1', '0.2.1')]) })
    await w.find('[data-pack-remove="fr"]').trigger('click')
    await flushPromises()
    expect(confirmText()).toContain('Retirer le greffon')
    expect(confirmText()).not.toContain('Retirer tous')
  })

  it('does not settle an Update because an offered-only pack appeared mid-poll', async () => {
    vi.useFakeTimers()
    try {
      const base = packRow('fr', '0.2.0', '0.2.1')
      const { w, table } = await mountView({ '/api/locale': localeWithPacks([base]) })
      await w.get('[data-pack-update="fr"]').trigger('click')
      await flushPromises()
      // Same installed versions, plus a pack that is only offered.
      ;(table as Record<string, unknown>)['/api/locale'] = localeWithPacks([{
        ...base,
        packs: [...base.packs, { id: THIRD, source: 'someone/fr-extra', installed: null, offered: '1.0.0' }],
      }])
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.find('[data-pack-busy]').exists()).toBe(true)
    } finally {
      vi.useRealTimers()
    }
  })

  it("settles an Update on a third party's version moving, the official one staying put", async () => {
    vi.useFakeTimers()
    try {
      const news = (third: string) => frTwoPacks({
        overlaps: [],
        update_available: third !== '1.1.0',
        packs: [
          { id: OFFICIAL, source: null, installed: '0.2.1', offered: '0.2.1' },
          { id: THIRD, source: 'someone/fr-extra', installed: third, offered: '1.1.0' },
        ],
      })
      const { w, table } = await mountView({ '/api/locale': localeWithPacks([news('1.0.0')]) })
      await w.get('[data-pack-update="fr"]').trigger('click')
      await flushPromises()
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.find('[data-pack-busy]').exists()).toBe(true)
      ;(table as Record<string, unknown>)['/api/locale'] = localeWithPacks([news('1.1.0')])
      await vi.advanceTimersByTimeAsync(2000)
      expect(w.find('[data-pack-busy]').exists()).toBe(false)
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('ConfigView — table of contents', () => {
  beforeEach(resetMocks)

  it('lists one entry per section, with the label of its card', async () => {
    const { w } = await mountView()
    const links = w.findAll('[data-toc-link]')
    // No more "Dernières erreurs": the card moved to the System tab, and the
    // table of contents must not keep an entry pointing at nothing. Ten cards
    // are seven here (task 4): "Langue et affichage" folds in the old
    // "Langue", "Date et heure" and "Incrustations" entries, and "Lecteur"
    // folds in "Volume maintenu" and "Déplacement". "Réveils" came with the
    // alarms, an eighth card of its own; "Égaliseur" a ninth, right after
    // the audio output it shapes.
    expect(links.map((l) => l.text())).toEqual([
      'Mises à jour', 'Plugins', 'Sortie audio', 'Égaliseur', 'Langue et affichage', 'Démarrage',
      'Réveils', 'Lecteur', "Pochettes d'album",
    ])
    // Hidden on small screens: the column follows the shell width, there is no
    // room for it on mobile.
    expect(w.find('[data-toc]').classes()).toContain('hidden')
  })

  it('lists one entry per card, not one per former card', async () => {
    const { w } = await mountView({})
    const entries = w.findAll('[data-toc-link]').map((l) => l.text())
    expect(entries).toHaveLength(9)
    expect(entries).not.toContain('Incrustations')
  })

  it('a click smoothly scrolls to the section and marks it active', async () => {
    const { w } = await mountView()
    const scrollIntoView = vi.fn()
    const target = w.find('#audio')
    expect(target.exists()).toBe(true)
    target.element.scrollIntoView = scrollIntoView
    // "Sortie audio" is now the third link: "Mises à jour" and "Plugins"
    // both precede it.
    await w.findAll('[data-toc-link]')[2]!.trigger('click')
    expect(scrollIntoView).toHaveBeenCalledWith({ behavior: 'smooth' })
    expect(w.findAll('[data-toc-link]')[2]!.attributes('aria-current')).toBe('true')
  })

  it('labels every save button with the word the other pages use', async () => {
    // Six plugin packs say `btn_save = "Enregistrer"`; this page said
    // "Changer" in nine places. The owner asked for consistency, so the
    // word is theirs, not a new one.
    //
    // **The count is a fact about the card layout, and task 4 changed
    // it**: merging ten cards into seven merged three save buttons into
    // one (language + date/time + overlays, now `saveDisplay`) and two
    // into one (volume hold + seeking, now one `saveSettings` button), so
    // nine becomes **six**. Do not delete the count — it is the only test
    // proving every site was renamed rather than most.
    const { w } = await mountView({})
    const texts = w.findAll('button').map((b) => b.text())
    expect(texts).not.toContain('Changer')
    expect(texts.filter((t) => t === 'Enregistrer')).toHaveLength(6)
  })

  it('says what the volume-hold delays actually govern', async () => {
    // Two millisecond fields under a three-word title said nothing about
    // what they do. The core only arms these on a **held key**: a direct
    // volume change arms nothing.
    const { w } = await mountView({})
    expect(w.find('[data-hold-hint]').text()).toContain('touche de volume')
  })

  it('scrolling updates the active section (scrollspy)', async () => {
    const { w } = await mountView()
    expect(ioCallback).not.toBeNull()
    ioCallback!([{ target: w.find('#display').element, isIntersecting: true }])
    ioCallback!([{ target: w.find('#plugins').element, isIntersecting: false }])
    await w.vm.$nextTick()
    const activeLinks = w.findAll('[data-toc-link][aria-current="true"]')
    expect(activeLinks).toHaveLength(1)
    expect(activeLinks[0]!.text()).toBe('Langue et affichage')
  })
})

describe('ConfigView — lock sound', () => {
  beforeEach(resetMocks)

  /** Fake `EventSource` so a test can push a player frame to the page. */
  class FakePlayerStream {
    static last: FakePlayerStream | null = null
    onmessage: ((e: MessageEvent) => void) | null = null
    constructor(public url: string) { FakePlayerStream.last = this }
    close() {}
    push(frame: Record<string, unknown>) {
      this.onmessage?.({ data: JSON.stringify(frame) } as MessageEvent)
    }
  }

  const LOCK_CATALOGUE = {
    lock_sound_label: 'Son du verrou', lock_sound_none: 'Aucun',
    lock_sound_a: 'Deux notes', lock_sound_b: 'Petit carillon', lock_sound_c: 'Cloche',
    lock_sound_d: 'Marimba feutré', lock_sound_e: 'Xylophone pentatonique',
    lock_sound_preview: "Jouer sur l'appareil",
    lock_sound_muted_note: 'Muet : rien ne sera entendu.',
    lock_sound_volume_label: 'Volume du son du verrou',
    lock_sound_volume_1: 'Doux', lock_sound_volume_2: 'Normal', lock_sound_volume_3: 'Fort', lock_sound_volume_4: 'Très fort',
  }

  async function mountLock(sound: string) {
    vi.stubGlobal('EventSource', FakePlayerStream)
    const base = payloads()
    return mountView({
      '/api/i18n': { ...CATALOGUE, ...LOCK_CATALOGUE },
      '/api/settings': { ...(base['/api/settings'] as object), lock_sound: sound },
    })
  }

  function lockSelect(w: VueWrapper) {
    return w.findAllComponents(Select).find((s) => s.find('[data-lock-sound-select]').exists())!
  }

  it('lock_sound_select_shows_the_saved_value_and_saves_it', async () => {
    const { w, puts } = await mountLock('c')
    expect(w.get('[data-lock-sound-select]').text()).toContain('C · Cloche')
    await lockSelect(w).vm.$emit('update:modelValue', 'e')
    await flushPromises()
    await w.find('[data-player-change]').trigger('click')
    await flushPromises()
    expect((puts[0]!.body as { lock_sound: string }).lock_sound).toBe('e')
  })

  it('lock_sound_volume_select_shows_the_level_saves_it_and_previews_it', async () => {
    const { w, puts, posts } = await mountLock('c')
    expect(w.get('[data-lock-sound-volume-select]').text()).toContain('2 · Normal')
    const volume = w.findAllComponents(Select).find((s) => s.find('[data-lock-sound-volume-select]').exists())!
    await volume.vm.$emit('update:modelValue', '4')
    await flushPromises()
    await w.find('[data-player-change]').trigger('click')
    await flushPromises()
    expect((puts[0]!.body as { lock_sound_volume: number }).lock_sound_volume).toBe(4)
    await w.find('[data-lock-sound-preview]').trigger('click')
    await flushPromises()
    expect(posts.at(-1)!.body).toEqual({ sound: 'c', volume: 4 })
  })

  it('preview_posts_the_value_on_screen', async () => {
    const { w, posts } = await mountLock('c')
    await lockSelect(w).vm.$emit('update:modelValue', 'b')
    await flushPromises()
    await w.get('[data-lock-sound-preview]').trigger('click')
    await flushPromises()
    // The level on screen goes with the sound (the reference, 2, here).
    expect(posts).toEqual([{ url: '/api/lock-sound/preview', body: { sound: 'b', volume: 2 } }])
  })

  it('preview_429_is_a_quiet_no_op_but_another_refusal_still_toasts', async () => {
    const { w } = await mountLock('b')
    // A queued preview answers 429 at once: pressing again is not a failure.
    vi.stubGlobal('fetch', vi.fn(async () => new Response(null, { status: 429 })))
    await w.get('[data-lock-sound-preview]').trigger('click')
    await flushPromises()
    expect(toast.error).not.toHaveBeenCalled()
    vi.stubGlobal('fetch', vi.fn(async () => new Response(null, { status: 500 })))
    await w.get('[data-lock-sound-preview]').trigger('click')
    await flushPromises()
    expect(toast.error).toHaveBeenCalledWith('HTTP 500')
  })

  it('preview_is_disabled_for_none', async () => {
    const { w, posts } = await mountLock('none')
    const btn = w.get('[data-lock-sound-preview]')
    expect(btn.attributes('disabled')).toBeDefined()
    expect(btn.attributes('aria-label')).toBe("Jouer sur l'appareil")
    await btn.trigger('click')
    expect(posts).toEqual([])
  })

  it('preview_shows_the_muted_note', async () => {
    const { w } = await mountLock('a')
    const stream = FakePlayerStream.last!
    const frame = { source: 'radio', volume: 60, standby: false, muted: false }
    stream.push({ ...frame, playback: 'playing' })
    await flushPromises()
    expect(w.find('[data-lock-sound-note]').exists()).toBe(false)
    stream.push({ ...frame, muted: true, playback: 'playing' })
    await flushPromises()
    expect(w.get('[data-lock-sound-note]').text()).toBe('Muet : rien ne sera entendu.')
    // Paused is no longer silent: the chime plays, so there is no note.
    stream.push({ ...frame, muted: false, playback: 'paused' })
    await flushPromises()
    expect(w.find('[data-lock-sound-note]').exists()).toBe(false)
  })
})
