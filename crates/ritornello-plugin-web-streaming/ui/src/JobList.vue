<script setup lang="ts">
import { computed, ref } from 'vue'
import { Button } from '@ritornello/ui'
import { faultText, jobProgress, noteText, rowTitle, stateText, targetText, type Job, type T } from './data'

const props = defineProps<{ t: T; jobs: Job[] }>()
defineEmits<{ cancel: [id: number] }>()

/** Past this many tracks a job starts folded: an album would push the rest of the page away. */
const OPEN_UP_TO = 8

/** What the operator folded or unfolded, by job; the others follow [`OPEN_UP_TO`]. */
const chosen = ref<Record<number, boolean>>({})

/**
 * A row's state, and its percentage while it runs. One string: a space left
 * alone at the head of a `<template v-if>` is a whitespace-only text node,
 * which Vue's compiler drops, and "running42%" was shown.
 */
function rowState(r: Job['rows'][number]): string {
  const state = stateText(props.t, r.state)
  return r.state === 'running' && r.percent !== undefined ? `${state} ${Math.round(r.percent)}%` : state
}

function videos(count: number): string {
  return count === 1 ? props.t('count_videos_one') : props.t('count_videos', { count })
}

/** Newest first: what the operator just asked for is on top. */
const shown = computed(() =>
  [...props.jobs]
    .sort((a, b) => b.id - a.id)
    .map((job) => {
      const progress = jobProgress(job)
      const active = job.state === 'queued' || job.state === 'running'
      const open = chosen.value[job.id] ?? progress.total <= OPEN_UP_TO
      const rows = job.rows.map((row, i) => ({ row, i }))
      return {
        job,
        progress,
        active,
        open,
        // Folded, a running job still says which track it is at.
        rows: open ? rows : rows.filter(({ row }) => row.state === 'running' || row.state === 'converting'),
        unreached: open ? (job.unreached ?? []) : [],
      }
    }),
)
</script>

<template>
  <p v-if="!jobs.length" class="text-sm text-muted-foreground">{{ t('jobs_empty') }}</p>
  <ul v-else class="space-y-4 text-sm">
    <li v-for="{ job: j, progress, active, open, rows, unreached } in shown" :key="j.id" class="space-y-1" data-job>
      <div class="flex flex-wrap items-center gap-2">
        <span class="font-medium">{{ t('job_line', { id: j.id, target: targetText(j.target) }) }}</span>
        <span class="text-muted-foreground" data-job-state>{{ stateText(t, j.state) }}</span>
        <!-- One track says all this on its own line. -->
        <template v-if="progress.total > 1">
          <span v-if="j.state === 'running'" class="text-muted-foreground tabular-nums" data-job-progress>
            {{ t('job_progress', { over: progress.over, total: progress.total, percent: progress.percent }) }}
          </span>
          <span v-else class="text-muted-foreground" data-job-count>{{ videos(progress.total) }}</span>
          <span v-if="progress.failed" class="text-destructive" data-job-failed>
            {{ t('job_failed', { count: progress.failed }) }}
          </span>
        </template>
        <span v-if="j.detail" class="text-destructive">{{ faultText(t, j.detail) }}</span>
        <Button
          v-if="progress.total > 1"
          variant="ghost"
          size="sm"
          :aria-expanded="open"
          data-job-fold
          @click="chosen[j.id] = !open"
        >
          {{ open ? t('job_hide') : t('job_show') }}
        </Button>
        <Button v-if="active" variant="outline" size="sm" data-job-cancel @click="$emit('cancel', j.id)">
          {{ t('btn_cancel') }}
        </Button>
      </div>
      <div
        v-if="j.state === 'running' && progress.total > 1"
        class="h-1.5 w-full overflow-hidden rounded-full bg-muted"
        role="progressbar"
        :aria-label="t('job_line', { id: j.id, target: targetText(j.target) })"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="progress.percent"
        data-job-bar
      >
        <div class="h-full bg-primary" :style="{ width: `${progress.percent}%` }" />
      </div>
      <ul v-if="rows.length || unreached.length" class="space-y-0.5 pl-4">
        <li v-for="{ row: r, i } in rows" :key="i" class="flex flex-wrap gap-x-2" data-job-row>
          <span class="min-w-0 flex-1 truncate" data-job-row-title>{{ rowTitle(t, j.rows, i) }}</span>
          <span class="text-muted-foreground" data-job-row-state>{{ rowState(r) }}</span>
          <span
            v-if="r.detail"
            class="min-w-0 wrap-anywhere"
            :class="r.state === 'failed' ? 'text-destructive' : 'text-muted-foreground'"
          >
            {{ faultText(t, r.detail) }}
          </span>
          <span v-for="(n, k) in r.notes ?? []" :key="k" class="w-full min-w-0 pl-2 text-muted-foreground wrap-anywhere" data-job-row-note>
            {{ noteText(t, n) }}
          </span>
        </li>
        <!-- What has no row yet, one line per preset. -->
        <li v-for="u in unreached" :key="`u${u.preset}`" class="flex flex-wrap gap-x-2" data-job-unreached>
          <span class="min-w-0 flex-1 truncate">{{ u.title || t('row_preset', { preset: u.preset }) }}</span>
          <span v-if="u.kind === 'playlist' && u.count" class="text-muted-foreground">{{ videos(u.count) }}</span>
          <span v-if="active" class="text-muted-foreground">{{ stateText(t, 'pending') }}</span>
        </li>
      </ul>
    </li>
  </ul>
</template>
