// Project-owned business folders. Hidden metadata remains protocol-compatible.
pub(crate) fn path(legacy: &str, chinese: bool) -> String {
    if !chinese {
        return legacy.into();
    }
    legacy
        .split('/')
        .map(|part| match part {
            "00_Project" => "00_项目资料",
            "01_Visual_Bible" => "01_视觉圣经",
            "02_Assets" => "02_资产库",
            "03_Storyboards" => "03_分镜",
            "04_Shots" => "04_镜头",
            "05_Animatic" => "05_动态分镜",
            "06_Audio" => "06_音频",
            "07_Editing" => "07_剪辑",
            "08_Delivery" => "08_交付",
            "09_Archive" => "09_归档",
            "Characters" => "人物",
            "Costumes" => "服装",
            "Props" => "道具",
            "Locations" => "场景",
            "Environments" => "环境",
            "References" => "参考素材",
            "ShotImages" => "镜头图片",
            "Keyframes" => "关键帧",
            "Images" => "图片",
            "Videos" => "视频",
            "Masks" => "遮罩",
            "Prompts" => "提示词",
            "Revisions" => "修订",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("/")
}
