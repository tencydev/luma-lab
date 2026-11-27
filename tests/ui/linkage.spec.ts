import { test, expect } from "@playwright/test";
import { mockDesktop } from "./desktop-fixture";

test("asset-shot navigation never carries another project's focus into offline cache", async ({
  page,
}) => {
  await mockDesktop(page, true, true);
  await page.addInitScript(() => {
    type Call = { command: string; args: Record<string, unknown> };
    const environment = window as unknown as {
      __TAURI_INTERNALS__: {
        invoke: (
          command: string,
          args?: Record<string, unknown>,
        ) => Promise<unknown>;
      };
      __LINKAGE_CALLS__: Call[];
    };
    const original = environment.__TAURI_INTERNALS__.invoke;
    const calls: Call[] = [];
    environment.__LINKAGE_CALLS__ = calls;
    const first = "11111111-1111-4111-8111-111111111111";
    const second = "44444444-4444-4444-8444-444444444444";
    const shotId = "55555555-5555-4555-8555-555555555555";
    environment.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      calls.push({ command, args: structuredClone(args) });
      if (command === "list_projects") {
        const projects = (await original(command, args)) as Record<
          string,
          unknown
        >[];
        return [
          ...projects,
          {
            ...projects[0],
            project_id: second,
            name: "离线项目 B",
            root: "/tmp/luma-ui-offline-b",
            available: false,
          },
        ];
      }
      if (command === "get_asset_shots") {
        return {
          total: 1,
          items: [
            {
              shot_id: shotId,
              code: "S012",
              title: "导航测试镜头",
              shot_versions: [1],
            },
          ],
        };
      }
      if (command === "list_shots") return { items: [], total: 0 };
      if (command === "get_shot") {
        if (args.projectId !== first)
          throw new Error("Cross-project shot request rejected");
        return {
          project_id: first,
          shot_id: shotId,
          code: "S012",
          title: "导航测试镜头",
          current_version: null,
          base_asset_id: null,
          versions: [],
          created_at: "2026-11-10T10:00:00Z",
          updated_at: "2026-11-10T10:00:00Z",
        };
      }
      return original(command, args);
    };
  });
  await page.goto("/");
  await page.getByRole("button", { name: "进入项目", exact: true }).click();
  await page.getByRole("button", { name: "权威资产库", exact: true }).click();
  await page.locator(".asset-card").first().click();
  await expect(
    page.getByRole("region", { name: "资产关联镜头" }),
  ).toContainText("S012");
  await page.getByRole("button", { name: "S012 · V001", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "选择底图文件", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "项目中心" }).click();
  await page.getByRole("button", { name: "查看缓存", exact: true }).click();
  await page.getByRole("button", { name: "镜头与分镜", exact: true }).click();
  const calls = () =>
    page.evaluate(
      () =>
        (
          window as unknown as {
            __LINKAGE_CALLS__: {
              command: string;
              args: Record<string, unknown>;
            }[];
          }
        ).__LINKAGE_CALLS__,
    );
  await expect
    .poll(async () =>
      (await calls()).some(
        (call) =>
          call.command === "list_shots" &&
          call.args.projectId === "44444444-4444-4444-8444-444444444444",
      ),
    )
    .toBeTruthy();
  expect(
    (await calls()).filter(
      (call) =>
        call.command === "get_shot" &&
        call.args.projectId === "44444444-4444-4444-8444-444444444444",
    ),
  ).toHaveLength(0);
  await expect(page.getByRole("alert")).toHaveCount(0);
});
