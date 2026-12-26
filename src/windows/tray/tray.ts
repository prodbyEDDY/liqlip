import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "../../app.css";
import { mount } from "svelte";
import { initAppearance } from "$lib/appearance";
import { trackInput } from "$lib/motion/input";
import Tray from "./Tray.svelte";

initAppearance();
trackInput();

const app = mount(Tray, { target: document.getElementById("app")! });

export default app;
