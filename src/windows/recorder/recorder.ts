import "@fontsource-variable/inter";
import "../../app.css";
import { mount } from "svelte";
import { initAppearance } from "$lib/appearance";
import Recorder from "./Recorder.svelte";

initAppearance();

const app = mount(Recorder, { target: document.getElementById("app")! });

export default app;
