import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "../../app.css";
import { mount } from "svelte";
import { initAppearance } from "$lib/appearance";
import { trackInput } from "$lib/motion/input";
import Picker from "./Picker.svelte";

// Paint the mirrored theme/locale before mount so the first frame is already correct;
// the authoritative Settings.general arrives right after (settings_get).
initAppearance();
trackInput();

const app = mount(Picker, { target: document.getElementById("app")! });

export default app;
