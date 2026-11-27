export type Settings = {
  project_type: string;
  aspect_ratio: string;
  fps: number;
  width: number;
  height: number;
  template: string;
};

export type Project = {
  project_id: string;
  name: string;
  root: string;
  available: boolean;
  last_opened: string;
  created_at: string;
  settings: Settings;
};
