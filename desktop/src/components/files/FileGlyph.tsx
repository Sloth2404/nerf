import {
  File,
  FileArchive,
  FileAudio,
  FileCode,
  FileImage,
  FileText,
  FileVideo,
  Folder,
  type LucideIcon,
} from "lucide-react";

import { cn } from "../../shared/cn";
import type { SelectedItem } from "../../shared/types";

interface FilePresentation {
  Icon: LucideIcon;
  tint: string;
  foreground: string;
  description: string;
}

const IMAGE = new Set(["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif", "svg", "raw"]);
const VIDEO = new Set(["mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "flv", "mpeg", "mpg"]);
const AUDIO = new Set(["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma", "aiff"]);
const ARCHIVE = new Set(["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso", "dmg"]);
const CODE = new Set(["rs", "ts", "tsx", "js", "jsx", "json", "toml", "yaml", "yml", "html", "css", "py", "java", "kt", "c", "h", "cpp", "hpp", "cs", "go", "sh", "ps1", "sql", "xml"]);
const DOCUMENT = new Set(["pdf", "doc", "docx", "txt", "md", "rtf", "odt", "xls", "xlsx", "csv", "ppt", "pptx", "key", "pages", "numbers"]);

function extensionOf(item: SelectedItem): string {
  return (item.extension ?? "").toLowerCase().replace(/^\./, "");
}

/** Maps an item to a consistent icon, tint, and human label. */
export function filePresentation(item: SelectedItem): FilePresentation {
  if (item.kind === "folder") {
    return { Icon: Folder, tint: "var(--accent)", foreground: "var(--accent-ink)", description: "Folder" };
  }

  const ext = extensionOf(item);
  if (IMAGE.has(ext)) {
    return { Icon: FileImage, tint: "#d94a78", foreground: "#d94a78", description: "Image" };
  }
  if (VIDEO.has(ext)) {
    return { Icon: FileVideo, tint: "#7a69f2", foreground: "#8a7bf5", description: "Video" };
  }
  if (AUDIO.has(ext)) {
    return { Icon: FileAudio, tint: "#d97a12", foreground: "#d98a2b", description: "Audio" };
  }
  if (ARCHIVE.has(ext)) {
    return { Icon: FileArchive, tint: "#b8861e", foreground: "#c0922f", description: "Archive" };
  }
  if (CODE.has(ext)) {
    return { Icon: FileCode, tint: "#2f9e91", foreground: "#36ad9f", description: "Code" };
  }
  if (ext === "pdf") {
    return { Icon: FileText, tint: "#d94b4b", foreground: "#e06060", description: "PDF document" };
  }
  if (DOCUMENT.has(ext)) {
    return { Icon: FileText, tint: "#3d82d8", foreground: "#5592e0", description: "Document" };
  }
  return { Icon: File, tint: "#8a8a91", foreground: "#8a8a91", description: ext ? `${ext.toUpperCase()} file` : "File" };
}

interface FileGlyphProps {
  item: SelectedItem;
  size?: "sm" | "md" | "lg";
}

export function FileGlyph({ item, size = "md" }: FileGlyphProps) {
  const { Icon, tint, foreground } = filePresentation(item);
  const dimensions =
    size === "lg"
      ? "h-12 w-12 rounded-[14px]"
      : size === "sm"
        ? "h-8 w-8 rounded-[9px]"
        : "h-10 w-10 rounded-[12px]";
  const iconSize = size === "lg" ? 21 : size === "sm" ? 15 : 18;

  return (
    <span
      aria-hidden="true"
      className={cn("flex shrink-0 items-center justify-center border border-line", dimensions)}
      style={{
        backgroundColor: `color-mix(in srgb, ${tint} 13%, transparent)`,
        color: foreground,
      }}
    >
      <Icon size={iconSize} strokeWidth={1.8} />
    </span>
  );
}
