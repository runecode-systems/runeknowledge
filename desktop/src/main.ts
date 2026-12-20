import { getCurrentWindow } from "@tauri-apps/api/window";
import { createApp } from "vue";
import App from "./App.vue";
import "./theme.css";
import "./style.css";

async function mount() {
  let app: InstanceType<typeof App> | undefined;
  let closeGuardUnavailable = false;
  try {
    await getCurrentWindow().onCloseRequested(event => {
      event.preventDefault();
      void app?.requestClose();
    });
  } catch {
    closeGuardUnavailable = true;
  }
  app = createApp(App, { closeGuardUnavailable }).mount("#app") as InstanceType<typeof App>;
}

void mount();
