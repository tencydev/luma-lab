import { test, expect } from "@playwright/test";
import { mockDesktop } from "./desktop-fixture";

test("gold identity, empty state, native dialog keyboard behavior and responsive layout", async ({
  page,
}) => {
  await mockDesktop(page);
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "项目中心." })).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
  expect(
    await page
      .locator("button.primary")
      .first()
      .evaluate((element) => getComputedStyle(element).backgroundColor),
  ).toBe("rgb(255, 189, 41)");
  const logo = page.locator(".brand-logo");
  expect(
    await logo.evaluate(
      (element: HTMLImageElement) =>
        element.complete && element.naturalWidth > 0,
    ),
  ).toBeTruthy();
  await page.getByRole("button", { name: "新建项目", exact: true }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await expect(page.getByLabel("项目名称")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.screenshot({
    path: "test-results/project-center.png",
    fullPage: true,
  });
  await page.setViewportSize({ width: 920, height: 640 });
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBeTruthy();
});

test("project search, empty search recovery and creation are connected to IPC", async ({
  page,
}) => {
  await mockDesktop(page, true);
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "界面测试项目", exact: true }),
  ).toBeVisible();
  await page.getByLabel("搜索项目").fill("not-found");
  await expect(
    page.getByRole("heading", { name: "没有找到匹配的项目" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "清除筛选" }).click();
  await page.getByRole("button", { name: "进入项目" }).click();
  await expect(page.getByRole("heading", { name: "项目资料" })).toBeVisible();
  await page.getByRole("button", { name: "项目中心" }).click();
  await page.getByRole("button", { name: "新建项目", exact: true }).click();
  await page.getByLabel("项目名称").fill("新建测试项目");
  await page.getByRole("button", { name: "选择文件夹" }).click();
  await page.getByRole("button", { name: "创建项目", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "新建测试项目." }),
  ).toBeVisible();
});

test("project hierarchy and Chinese location labels preserve real IPC paths", async ({
  page,
}) => {
  await mockDesktop(page, true, true);
  await page.goto("/");
  await expect(page.locator(".path")).toHaveText(
    "临时文件夹 / luma-ui-fixture",
  );
  await page.getByRole("button", { name: "进入项目", exact: true }).click();
  const project = page.getByRole("region", { name: "当前项目", exact: true });
  await expect(project.locator(".current-project strong")).toHaveText(
    "界面测试项目",
  );
  await expect(
    project.getByRole("group", { name: "资产与创作" }),
  ).toContainText("权威资产库");
  await expect(project.getByRole("group", { name: "项目管理" })).toContainText(
    "项目总览",
  );
  await expect(page.locator(".details")).toContainText(
    "临时文件夹 / luma-ui-fixture",
  );
  const sizes = await project.evaluate((element) => ({
    name: parseFloat(
      getComputedStyle(element.querySelector(".current-project strong")!)
        .fontSize,
    ),
    primary: parseFloat(
      getComputedStyle(element.querySelector(".project-tools .nav")!).fontSize,
    ),
    secondary: parseFloat(
      getComputedStyle(element.querySelector(".nav-secondary")!).fontSize,
    ),
  }));
  expect(sizes.name).toBeGreaterThan(sizes.primary);
  expect(sizes.primary).toBeGreaterThan(sizes.secondary);
  await page.screenshot({
    path: "test-results/project-hierarchy.png",
    fullPage: true,
  });
  await page.getByRole("button", { name: "权威资产库", exact: true }).click();
  await page.locator(".asset-card").first().click();
  await expect(page.getByRole("region", { name: "资产详情" })).toContainText(
    "02_资产库 / 人物 / test / V001.png",
  );
  await page.getByRole("button", { name: "导入新版本", exact: true }).click();
  await page.getByRole("button", { name: "选择图片", exact: true }).click();
  await expect(page.getByRole("dialog").locator("input[readonly]")).toHaveValue(
    "临时文件夹 / luma-ui-fixture.png",
  );
  await page
    .getByRole("button", { name: "创建草稿新版本", exact: true })
    .click();
  const source = await page.evaluate(
    () =>
      (
        window as unknown as {
          __LUMA_TEST_CALLS__: {
            command: string;
            args: Record<string, unknown>;
          }[];
        }
      ).__LUMA_TEST_CALLS__.findLast((call) => call.command === "import_asset")
        ?.args.source,
  );
  expect(source).toBe("/tmp/luma-ui-fixture.png");
  await page.setViewportSize({ width: 920, height: 640 });
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBeTruthy();
});
