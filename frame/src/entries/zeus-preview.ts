import { mount } from "svelte";
import ZeusChromePreview from "../app/zeus/ZeusChromePreview.svelte";

const target = document.getElementById("root");
if (!(target instanceof HTMLElement)) throw new Error("Zeus preview root missing");
mount(ZeusChromePreview, { target });
