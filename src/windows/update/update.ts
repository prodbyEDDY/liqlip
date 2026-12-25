import "@fontsource-variable/inter";
import "../../app.css";
import { mount } from "svelte";
import { initAppearance } from "$lib/appearance";
import Update from "./Update.svelte";

initAppearance();

const app = mount(Update, { target: document.getElementById("app")! });

export default app;
