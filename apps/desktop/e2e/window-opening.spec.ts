import { expect, test } from "@playwright/test";

test("the workspace enters once and navigation keeps the same surface", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.addInitScript(() => {
    document.addEventListener("animationstart", event => {
      if (event.animationName === "workspace-open" && (event.target as Element).id === "main-content") {
        const root = document.documentElement;
        root.dataset.entries = String(Number(root.dataset.entries || 0) + 1);
      }
    });
  });
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("data-entries", "1");
  await page.getByRole("link", { name: "Library", exact: true }).filter({ visible: true }).first().click();
  await expect(page).toHaveURL(/library/);
  await expect(page.locator("main")).toBeFocused();
  await expect(page.locator("html")).toHaveAttribute("data-entries", "1");
});

test("reduced motion and floating recording controls skip the entrance", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await expect(page.locator("main")).toHaveCSS("animation-name", "none");
  await page.emulateMedia({ reducedMotion: "no-preference" });
  for (const hash of ["recording-indicator", "meeting-indicator"]) {
    await page.goto("about:blank");
    await page.goto("/#/" + hash);
    await expect(page.locator("html")).toHaveAttribute("data-surface", "pill");
    await expect(page.locator(".workspace-opening")).toHaveCount(0);
  }
});
