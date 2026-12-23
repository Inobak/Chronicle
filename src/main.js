import { mount } from "svelte";
import "./app.css";
import { applyTheme, initialTheme } from "./lib/themes.js";
import App from "./App.svelte";

applyTheme(initialTheme());

export default mount(App, { target: document.getElementById("app") });
