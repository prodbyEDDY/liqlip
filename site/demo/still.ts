// The first picture of a recording. `src/windows/shots/stack.ts` takes it from the app by its address,
// `<LIQ_BASE>/temp/<name>`: here the base is the picture itself, and the rest is after a "#".
export let LIQ_BASE = "";
export const setStill = (url: string): void => {
  LIQ_BASE = `${url}#`;
};
