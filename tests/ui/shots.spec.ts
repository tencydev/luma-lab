import { test, expect, type Page } from "@playwright/test";
import { mockShotDesktop } from "./shot-fixture";

async function createShot(page: Page) {
  await mockShotDesktop(page);
  await page.goto("/");
  await page.getByRole("button", { name: "进入项目", exact: true }).click();
  await page.getByRole("button", { name: "镜头与分镜", exact: true }).click();
  await page.getByRole("button", { name: "新建镜头", exact: true }).click();
  await page.getByLabel("镜头短码").fill("S012");
  await page.getByLabel("镜头名称").fill("镜头编辑闭环");
  await page.getByRole("button", { name: "创建镜头目录", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "选择底图文件", exact: true }),
  ).toBeVisible();
}

async function drawRegion(page: Page) {
  await expect(page.getByAltText("当前镜头底图")).toBeVisible();
  await page.getByRole("button", { name: "绘制区域", exact: true }).click();
  const frame = page.getByTestId("shot-frame");
  await frame.scrollIntoViewIfNeeded();
  const bounds = (await frame.boundingBox())!;
  // Reverse-direction drag proves normalization, not just a fixed positive rectangle.
  await page.mouse.move(
    bounds.x + bounds.width * 0.8,
    bounds.y + bounds.height * 0.7,
  );
  await page.mouse.down();
  await page.mouse.move(
    bounds.x + bounds.width * 0.2,
    bounds.y + bounds.height * 0.1,
    { steps: 10 },
  );
  await page.mouse.up();
  await expect(page.getByLabel("对象名称")).toHaveValue("对象 1");
}

async function reopenShot(page: Page) {
  // Recreate the entire React tree. Only the isolated IPC fixture persists its DTO.
  await page.reload();
  await page.getByRole("button", { name: "进入项目", exact: true }).click();
  await page.getByRole("button", { name: "镜头与分镜", exact: true }).click();
  await page.locator(".shot-card").filter({ hasText: "S012" }).click();
}

test("isolated IPC: base → region → exact asset/PNG mask → new version → approval → reopen", async ({
  page,
}) => {
  await createShot(page);
  await page.getByRole("button", { name: "选择底图文件", exact: true }).click();
  await expect(page.getByLabel("镜头版本")).toHaveValue("1");
  const original = await page.evaluate(() =>
    structuredClone(window.__SHOT_TEST__.shot!.versions[0]),
  );
  await drawRegion(page);
  await page.getByLabel("对象名称").fill("主角区域");
  await page.getByLabel("摄影构图说明").fill("中景，保留原始底图与左侧光照");
  await expect(
    page.getByRole("button", { name: "提交镜头审核", exact: true }),
  ).toBeDisabled();

  await page.getByRole("button", { name: "绑定人物身份", exact: true }).click();
  let picker = page.getByRole("dialog");
  await expect(picker).toContainText("已有角色参考");
  await expect(
    picker.getByRole("button", { name: "绑定 V003", exact: true }),
  ).toHaveCount(0);
  await expect(
    picker.getByRole("button", { name: "绑定 V001", exact: true }),
  ).toHaveCount(0);
  await picker.getByRole("button", { name: "绑定 V002", exact: true }).click();
  await page
    .getByRole("button", { name: "选择已批准遮罩", exact: true })
    .click();
  picker = page.getByRole("dialog");
  await expect(picker).toContainText("已有整帧PNG蒙版");
  await expect(picker.getByRole("button", { name: /^绑定 V/ })).toHaveCount(1);
  await picker.getByRole("button", { name: "绑定 V002", exact: true }).click();
  await page.getByLabel("显示导入遮罩").check();
  await expect(page.getByAltText("选中对象的真实导入遮罩")).toHaveAttribute(
    "src",
    /^data:image\/png;base64,/,
  );
  await page
    .getByRole("button", { name: "保存草稿新版本", exact: true })
    .click();
  await expect(page.getByLabel("镜头版本")).toHaveValue("2");
  await expect(page.locator(".shot-review-bar")).toContainText(
    "尚无已批准采用版本",
  );
  const calls = await page.evaluate(() => window.__SHOT_TEST__.calls);
  const saved = calls.findLast(
    (call) => call.command === "save_shot_scene",
  )!.args;
  expect(saved).toMatchObject({
    projectId: "11111111-1111-4111-8111-111111111111",
    shotId: "55555555-5555-4555-8555-555555555555",
    sourceVersion: 1,
    cameraNote: "中景，保留原始底图与左侧光照",
    objects: [
      {
        object_id: expect.any(String),
        name: "主角区域",
        role: "character",
        z_index: 0,
        bindings: [
          {
            attribute: "identity",
            asset_id: "22222222-2222-4222-8222-222222222222",
            asset_version: 2,
          },
        ],
        mask: {
          asset_id: "77777777-7777-4777-8777-777777777777",
          asset_version: 2,
        },
      },
    ],
  });
  const object = (
    saved.objects as { x: number; y: number; width: number; height: number }[]
  )[0];
  expect(object.x).toBeCloseTo(0.2, 2);
  expect(object.y).toBeCloseTo(0.1, 2);
  expect(object.width).toBeCloseTo(0.6, 2);
  expect(object.height).toBeCloseTo(0.6, 2);
  expect(
    calls.find((call) => call.command === "import_shot_image")?.args,
  ).toMatchObject({ source: "/tmp/luma-ui-fixture.png" });
  await page.getByRole("button", { name: "提交镜头审核", exact: true }).click();
  await page.getByRole("button", { name: "批准并采用", exact: true }).click();
  await expect(page.locator(".shot-review-bar")).toContainText("当前采用 V002");
  const approved = await page.evaluate(() =>
    structuredClone(window.__SHOT_TEST__.shot),
  );
  expect(approved!.versions[0]).toEqual(original);
  expect(approved!.versions[1]).toMatchObject({
    version: 2,
    status: "APPROVED",
    base_asset_id: original.base_asset_id,
    base_asset_version: 1,
  });
  expect(approved!.current_version).toBe(2);
  expect(
    (await page.evaluate(() => window.__SHOT_TEST__.calls))
      .filter((call) => call.command === "set_shot_status")
      .map((call) => call.args),
  ).toEqual([
    {
      projectId: approved!.project_id,
      shotId: approved!.shot_id,
      version: 2,
      status: "REVIEW",
    },
    {
      projectId: approved!.project_id,
      shotId: approved!.shot_id,
      version: 2,
      status: "APPROVED",
    },
  ]);

  await reopenShot(page);
  await expect(page.getByLabel("镜头版本")).toHaveValue("2");
  await expect(page.getByLabel("镜头版本").locator("option")).toHaveCount(2);
  await expect(page.locator(".shot-review-bar")).toContainText("已批准");
  await expect(page.locator(".shot-review-bar")).toContainText("当前采用 V002");
  await expect(page.getByLabel("对象名称")).toHaveValue("主角区域");
  await expect(page.getByLabel("摄影构图说明")).toHaveValue(
    "中景，保留原始底图与左侧光照",
  );
  await expect(page.locator(".pinned-binding")).toHaveText([
    "人物身份22222222 / V002",
    "PNG77777777 / V002",
  ]);
  const rect = page.getByRole("button", {
    name: "选择对象 主角区域",
    exact: true,
  });
  expect(Number(await rect.getAttribute("x"))).toBeCloseTo(0.2, 2);
  expect(Number(await rect.getAttribute("width"))).toBeCloseTo(0.6, 2);
  await page.getByLabel("画布缩放").fill("1.5");
  expect(Number(await rect.getAttribute("width"))).toBeCloseTo(0.6, 2);
  await page.getByLabel("显示导入遮罩").check();
  await expect(page.getByAltText("选中对象的真实导入遮罩")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "保存草稿新版本", exact: true }),
  ).toBeDisabled();
  await page.getByLabel("镜头版本").selectOption("1");
  await expect(page.getByRole("button", { name: /^选择对象 / })).toHaveCount(0);
  await expect(page.getByLabel("摄影构图说明")).toHaveValue("");
  await page.getByLabel("镜头版本").selectOption("2");
  await expect(page.getByLabel("对象名称")).toHaveValue("主角区域");
  await expect(page.getByRole("alert")).toHaveCount(0);
  const reopenedCalls = await page.evaluate(() => window.__SHOT_TEST__.calls);
  expect(
    reopenedCalls.some((call) => call.command === "get_shot"),
  ).toBeTruthy();
  expect(
    reopenedCalls.findLast((call) => call.command === "shot_mask_preview")
      ?.args,
  ).toMatchObject({ version: 2, maskAssetVersion: 2 });
  expect(
    reopenedCalls.some((call) =>
      [
        "import_asset",
        "set_asset_status",
        "set_canonical_asset",
        "import_shot_mask",
      ].includes(call.command),
    ),
  ).toBeFalsy();
  await page.screenshot({
    path: "test-results/shot-editor.png",
    fullPage: true,
  });
});

test("isolated IPC: failed import/save/approval never reports success or discards edits", async ({
  page,
}) => {
  await createShot(page);
  await page.evaluate(() => {
    window.__SHOT_TEST__.failNext = "import_shot_image";
  });
  await page.getByRole("button", { name: "选择底图文件", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText(
    "测试注入失败：import_shot_image",
  );
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "选择底图文件", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "选择底图文件", exact: true }).click();
  await drawRegion(page);
  await page.evaluate(() => {
    window.__SHOT_TEST__.failNext = "save_shot_scene";
  });
  await page
    .getByRole("button", { name: "保存草稿新版本", exact: true })
    .click();
  await expect(page.getByRole("alert")).toContainText(
    "测试注入失败：save_shot_scene",
  );
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(page.getByLabel("镜头版本")).toHaveValue("1");
  await expect(page.getByLabel("对象名称")).toHaveValue("对象 1");
  await expect(
    page.getByRole("button", { name: "保存草稿新版本", exact: true }),
  ).toBeEnabled();
  expect(
    await page.evaluate(() => window.__SHOT_TEST__.shot!.versions.length),
  ).toBe(1);
  await page
    .getByRole("button", { name: "保存草稿新版本", exact: true })
    .click();
  await page.getByRole("button", { name: "提交镜头审核", exact: true }).click();
  await page.evaluate(() => {
    window.__SHOT_TEST__.failNext = "set_shot_status";
  });
  await page.getByRole("button", { name: "批准并采用", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText(
    "测试注入失败：set_shot_status",
  );
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(page.locator(".shot-review-bar")).toContainText(
    "尚无已批准采用版本",
  );
  await expect(
    page.getByRole("button", { name: "批准并采用", exact: true }),
  ).toBeEnabled();
  await reopenShot(page);
  await expect(page.getByLabel("镜头版本")).toHaveValue("2");
  await expect(page.locator(".shot-review-bar")).toContainText("待审核");
  await expect(page.locator(".shot-review-bar")).toContainText(
    "尚无已批准采用版本",
  );
  await expect(page.getByLabel("对象名称")).toHaveValue("对象 1");
});
