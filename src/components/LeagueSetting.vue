<script setup lang="ts">
// The league, at the top of the options: used by every check (currency prices, price check).
import { onMounted, onUnmounted, ref } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getSettings, saveSettings, type Settings } from "../settings";
import { currentLeague, loadLeagues, prices, refreshPrices } from "../prices";
import { t } from "../i18n";

const settings = ref<Settings | null>(null);
const leagueError = ref("");

async function setLeague(league: string) {
  // Saved over the settings as they are now.
  const fresh = await getSettings();
  const next: Settings = { ...fresh, prices: { ...fresh.prices, league } };
  settings.value = next;
  await saveSettings(next);
  refreshPrices(next.prices);
}

let unlisten: UnlistenFn | undefined;
onMounted(async () => {
  settings.value = await getSettings();
  unlisten = await listen<Settings>("settings-changed", ({ payload }) => (settings.value = payload));
  loadLeagues().catch((e) => (leagueError.value = String(e)));
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <div v-if="settings" class="league">
    <div class="row">
      <span class="name">{{ t("League") }}</span>
      <select :value="settings.prices.league" @change="setLeague(($event.target as HTMLSelectElement).value)">
        <option value="">
          {{ prices.leagues.length ? t("Current league: {league}", { league: currentLeague(prices.leagues) }) : t("Current league (softcore)") }}
        </option>
        <option v-for="l in prices.leagues" :key="l.name" :value="l.name">{{ l.displayName }}</option>
        <option
          v-if="settings.prices.league && !prices.leagues.some((l) => l.name === settings!.prices.league)"
          :value="settings.prices.league"
        >
          {{ settings.prices.league }}
        </option>
      </select>
    </div>
    <p class="help">
      {{ t("Used by every check: the currency prices and the price check.") }}
      <template v-if="!settings.prices.league">{{ t("Follows the new league by itself when it starts.") }}</template>
      <template v-if="leagueError"> · {{ leagueError }}</template>
    </p>
  </div>
</template>

<style scoped>
.league { border: 1px solid #4a4234; border-radius: 6px; background: #1e1a15; padding: 0.5rem 0.7rem; margin-bottom: 0.8rem; }
.row { display: flex; align-items: center; gap: 0.8rem; }
.name { color: #d8b36a; font-size: 1.1rem; }
select { background-color: #17140f; color: #e8e2d0; border: 1px solid #3a342a; border-radius: 4px; padding: 0.2rem 0.4rem; }
.help { color: #8a8170; font-size: 0.85em; margin: 0.3rem 0 0; }
</style>
