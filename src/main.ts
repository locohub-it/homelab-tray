import { mount } from "svelte";
import "./styles.css";
import App from "./App.svelte";

// No webview default menu (the panel has its own native context menu).
window.addEventListener("contextmenu", (e) => e.preventDefault());

mount(App, { target: document.getElementById("app")! });
