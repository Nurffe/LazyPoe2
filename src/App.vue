<script setup lang="ts">
import AppTooltip from "./components/AppTooltip.vue";
import MainView from "./views/MainView.vue";
import OverlayView from "./views/OverlayView.vue";
import LabelsView from "./views/LabelsView.vue";

// The overlay window loads index.html?view=overlay, the price labels index.html?view=labels.
const view = new URLSearchParams(window.location.search).get("view");
const isOverlay = view === "overlay";
</script>

<template>
  <LabelsView v-if="view === 'labels'" />
  <OverlayView v-else-if="isOverlay" />
  <MainView v-else />
  <AppTooltip />
</template>

<style>
:root {
  font-family: Inter, Avenir, Helvetica, Arial, sans-serif;
  font-size: 15px;
  color: #e8e2d0;
  background-color: #14110e;
}
body { margin: 0; }

/* Dropdown fallback: most views paint their own <select>, a few never got a rule and rendered
   white-on-white under WebKitGTK, whose themed <select> face ignores CSS colours until
   appearance is removed. Same story for the popped-up <option> list, which needs its own
   colours or keeps the system's light one. Component-scoped rules still win over these. */
select {
  appearance: none;
  -webkit-appearance: none;
  background-color: #1e1a15;
  color: #e8e2d0;
  border: 1px solid #3a342a;
  border-radius: 3px;
  padding: 0.2rem 1.5rem 0.2rem 0.4rem;
  font: inherit;
  background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='10' height='6'><path d='M1 1l4 4 4-4' fill='none' stroke='%23e8e2d0' stroke-width='1.5'/></svg>");
  background-repeat: no-repeat;
  background-position: right 0.45rem center;
}
option { background-color: #1e1a15; color: #e8e2d0; }

/* Scrollbars in the app's colours. */
::-webkit-scrollbar { width: 10px; height: 10px; }
::-webkit-scrollbar-track { background: #14110e; }
::-webkit-scrollbar-thumb { background: #3a342a; border-radius: 5px; border: 2px solid #14110e; }
::-webkit-scrollbar-thumb:hover { background: #6b604c; }
::-webkit-scrollbar-corner { background: #14110e; }
</style>
