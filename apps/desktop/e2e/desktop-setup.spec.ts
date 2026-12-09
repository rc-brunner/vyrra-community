import { createRequire } from "node:module";
import { expect, test, type Page } from "@playwright/test";
import type { AxeStatic } from "axe-core";

const require = createRequire(import.meta.url);

async function openFreshMac(page: Page) {
  await page.addInitScript(() => {
    let modelReady = false;
    let microphoneAllowed = false;
    const commands: string[] = [];

    Object.assign(window, {
      isTauri: true,
      setupCommands: commands,
      __TAURI_INTERNALS__: {
        invoke: async (command: string, args: { offline?: boolean; pane?: string }) => {
          commands.push(command);
          switch (command) {
            case "first_run_required":
              return sessionStorage.getItem("setup-complete") !== "yes";
            case "first_run_complete":
              sessionStorage.setItem("setup-complete", "yes");
              return;
            case "dictation_status":
              return {
                phase: "idle",
                model: modelReady ? "ready" : "missing",
                activeModel: modelReady ? "base" : null,
                elapsedMs: 0,
                level: 0,
                text: "",
                revision: 0,
                error: null,
                delivery: null,
              };
            case "dictation_install":
              if (!args.offline) throw Error("Download interrupted. Please retry.");
              modelReady = true;
              return;
            case "first_run_microphone":
              if (!microphoneAllowed) throw Error("Allow microphone access in System Settings.");
              return;
            case "meeting_open_settings":
              if (args.pane === "microphone") microphoneAllowed = true;
              return;
            default:
              throw Error("Unexpected native command " + command);
          }
        },
      },
    });
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Set up speech" })).toBeFocused();
}

test("recovers from a failed model download and guides microphone permission", async ({ page }) => {
  await openFreshMac(page);
  await expect(page.getByText("Multilingual · 148 MB")).toBeVisible();
  await page.addScriptTag({ path: require.resolve("axe-core") });
  expect(await page.evaluate(async () => {
    const axe: AxeStatic = Reflect.get(window, "axe");
    return (await axe.run(document.querySelector("main")!)).violations.map(({ id }) => id);
  })).toEqual([]);
  await page.getByRole("button", { name: "Download speech model" }).click();
  await expect(page.getByRole("alert")).toHaveText("Download interrupted. Please retry.");
  await page.getByRole("button", { name: "Choose local model" }).click();
  await expect(page.getByRole("status")).toHaveText("Speech model ready.");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Enable your microphone" })).toBeFocused();
  expect(await page.evaluate(() => Reflect.get(window, "setupCommands"))).not.toContain("first_run_microphone");
  await page.getByRole("button", { name: "Allow microphone" }).click();
  await expect(page.getByRole("alert")).toHaveText("Allow microphone access in System Settings.");
  await page.getByRole("button", { name: "Open System Settings" }).click();
  await page.getByRole("button", { name: "Check permission" }).click();
  await expect(page.getByRole("status")).toHaveText("Microphone access is on.");
  await page.getByRole("button", { name: "Open Vyrra" }).click();

  await expect(page.getByRole("heading", { name: "Speak naturally." })).toBeVisible();
  const commands: string[] = await page.evaluate(() => Reflect.get(window, "setupCommands"));
  expect(commands).not.toContain("dictation_action");
  await page.reload();
  await expect(page.getByRole("heading", { name: "Speak naturally." })).toBeVisible();
});

test("defers first-run setup without starting a download or requesting permission", async ({ page }) => {
  await openFreshMac(page);
  await page.getByRole("button", { name: "Set up later" }).click();
  await expect(page.getByRole("heading", { name: "Speak naturally." })).toBeVisible();
  const commands: string[] = await page.evaluate(() => Reflect.get(window, "setupCommands"));
  expect(commands).toContain("first_run_complete");
  expect(commands).not.toContain("dictation_install");
  expect(commands).not.toContain("first_run_microphone");
  await page.reload();
  await expect(page.getByRole("heading", { name: "Speak naturally." })).toBeVisible();
});
