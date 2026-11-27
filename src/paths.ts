// Localized location labels only. IPC always receives the original filesystem path.
const folderNames: Record<string, string> = {
  Documents: "文稿",
  Desktop: "桌面",
  Downloads: "下载",
  Movies: "影片",
  Pictures: "图片",
  Music: "音乐",
  Library: "资源库",
  "Application Support": "应用支持",
  "00_Project": "00_项目资料",
  "01_Visual_Bible": "01_视觉圣经",
  "02_Assets": "02_资产库",
  "03_Storyboards": "03_分镜",
  "04_Shots": "04_镜头",
  "05_Animatic": "05_动态分镜",
  "06_Audio": "06_音频",
  "07_Editing": "07_剪辑",
  "08_Delivery": "08_交付",
  "09_Archive": "09_归档",
  Characters: "人物",
  Costumes: "服装",
  Props: "道具",
  Locations: "场景",
  Environments: "环境",
  References: "参考素材",
  ShotImages: "镜头图片",
  Keyframes: "关键帧",
  Images: "图片",
  Videos: "视频",
  Masks: "遮罩",
  Prompts: "提示词",
  Revisions: "修订",
  ".lumalab": "项目数据",
  metadata: "元数据",
  checkpoints: "检查点",
  logs: "日志",
  backups: "备份",
};
export function displayPath(path: string): string {
  if (!path) return "";
  let location = path.replace(/^\/private\/tmp\//, "/tmp/");
  location = location
    .replace(/^\/Volumes\//, "外部磁盘/")
    .replace(/^\/Users\/[^/]+(?:\/|$)/, "用户文件夹/")
    .replace(/^\/private\/var\/folders\//, "系统临时目录/")
    .replace(/^\/var\/folders\//, "系统临时目录/")
    .replace(/^\/tmp(?:\/|$)/, "临时文件夹/");
  if (location.startsWith("/")) location = `本机磁盘${location}`;
  return location
    .split("/")
    .filter(Boolean)
    .map(
      (part) =>
        folderNames[part] ??
        part
          .replace(/^V(\d{3})-/, "版本$1-")
          .replace(/\.thumb\.jpg$/, ".缩略图.jpg"),
    )
    .join(" / ");
}
