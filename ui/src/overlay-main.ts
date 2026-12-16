import { mount } from "svelte";
import "./styles.css";
import Overlay from "./Overlay.svelte";

mount(Overlay, { target: document.getElementById("overlay")! });
