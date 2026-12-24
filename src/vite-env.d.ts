/// <reference types="svelte" />
/// <reference types="vite/client" />

// True only during Tauri builds (`TAURI_ENV_PLATFORM` set), allowing Rollup to tree-shake the browser mock.
declare const __TAURI_BUILD__: boolean;

// CSS-only side-effect packages (no bundled TS types).
declare module "@fontsource-variable/inter";
declare module "@fontsource-variable/jetbrains-mono";
