<script setup lang="ts">
// Price labels over the game, at the right of each line a screen read priced (the Runeshape
// tome's runes…). The mouse goes through. Kept while those names are still on screen: a cheap
// look at their area every 150 ms (no text read) notices at once that it changed; then, or
// every 2 s anyway, the area is read again and the labels go once the names are gone.
import { onMounted, onUnmounted, ref } from "vue";
import { startRepaintKick } from "../repaint-kick";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { matchNames, type ScreenLine } from "../item/screen-read";

interface Label {
  x: number;
  y: number;
  height: number;
  text: string;
  /** A reward without a price: greyed. */
  muted?: boolean;
}
interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

const labels = ref<Label[]>([]);
/** Hidden while the game isn't in front (the window stays on top of everything). */
const away = ref(false);
let watch: Area | null = null;
let names: string[] = [];
let misses = 0;
let timer: number | undefined;
/** The area's look when the labels appeared (see region_signature). */
let reference: number[] | null = null;
let busy = false;
let lastRead = 0;
/** Mean brightness change of the area's cells (0-255) worth reading the names again. */
const CHANGED = 8;
let unlisten: UnlistenFn | undefined;
const dpr = () => window.devicePixelRatio || 1;

/** How much the area changed since the labels appeared: mean change of its cells. */
function change(now: number[]): number {
  if (!reference || reference.length !== now.length || !now.length) return 0;
  let sum = 0;
  for (let i = 0; i < now.length; i++) sum += Math.abs(now[i] - reference[i]);
  return sum / now.length;
}

/**
 * Every 150 ms: a cheap look; when the area changed (or 2 s went by), the names are read at
 * once. Not closed on the look alone: a rune's tooltip over the tome changes it too.
 */
async function tick() {
  if (!watch || !labels.value.length || busy) return;
  busy = true;
  try {
    const now = await invoke<number[]>("region_signature", { area: watch });
    away.value = !now.length;
    if (!now.length) return;
    if (!reference) {
      reference = now;
      return;
    }
    if (change(now) >= CHANGED || Date.now() - lastRead > 2000) {
      await check();
      // Still there: this is how it looks now (a tooltip came, the glow moved…).
      if (labels.value.length && misses === 0) reference = now;
    }
  } catch {
    misses++;
    if (misses >= 3) close();
  } finally {
    busy = false;
  }
}

/** Reads the lines' area again: two reads in a row without most names, and the labels go. */
async function check() {
  if (!watch || !labels.value.length) return;
  lastRead = Date.now();
  try {
    const read = await invoke<{ focused: boolean; lines: ScreenLine[] }>("read_region", { area: watch });
    away.value = !read.focused;
    if (!read.focused) return;
    const found = new Set(matchNames(read.lines, names).map((m) => m.name));
    const still = names.filter((n) => found.has(n)).length;
    // No name found at all: closed. Some of them: maybe hidden for a moment (a tooltip).
    misses = still >= Math.max(1, Math.ceil(names.length / 2)) ? 0 : still === 0 ? 2 : misses + 1;
    if (misses >= 2) close();
  } catch {
    misses++;
    if (misses >= 3) close();
  }
}

function close() {
  stop();
  labels.value = [];
  invoke("hide_labels").catch(() => {});
}

function stop() {
  if (timer !== undefined) window.clearInterval(timer);
  timer = undefined;
}

const stopRepaintKick = startRepaintKick();
onMounted(async () => {
  document.documentElement.classList.add("labels");
  unlisten = await listen<{ labels: Label[]; watch: Area | null; names: string[] }>("labels", ({ payload }) => {
    stop();
    labels.value = payload.labels;
    watch = payload.watch;
    names = [...new Set(payload.names)];
    misses = 0;
    reference = null;
    lastRead = Date.now();
    away.value = false;
    if (labels.value.length && watch) timer = window.setInterval(tick, 150);
  });
});
onUnmounted(() => {
  stopRepaintKick();
  stop();
  unlisten?.();
});
</script>

<template>
  <div class="layer" :class="{ away }">
    <span
      v-for="(l, i) in labels"
      :key="i"
      class="tag"
      :class="{ muted: l.muted }"
      :style="{ left: `${l.x / dpr() + 10}px`, top: `${(l.y + l.height / 2) / dpr()}px` }"
      >{{ l.text }}</span
    >
  </div>
</template>

<style>
html.labels, html.labels body { background: transparent !important; overflow: hidden; }
</style>

<style scoped>
.layer { position: fixed; inset: 0; pointer-events: none; }
.layer.away { visibility: hidden; }
.tag {
  position: absolute;
  transform: translateY(-50%);
  padding: 0.1rem 0.45rem;
  border-radius: 4px;
  background: rgba(20, 17, 14, 0.92);
  border: 1px solid #6b5a2e;
  color: #e8c477;
  font-weight: 600;
  font-size: 0.95rem;
  white-space: nowrap;
  box-shadow: 0 2px 6px rgba(0, 0, 0, 0.6);
}
.tag.muted { color: #9a9283; border-color: #4a4338; font-weight: 400; font-size: 0.85rem; }
</style>
