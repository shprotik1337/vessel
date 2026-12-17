import type { CSSProperties } from "react";
import yandexLogo from "../assets/yandex_music.svg";

export type PlatformKind =
  | "soundcloud"
  | "deezer"
  | "yandex"
  | "spotify"
  | "you_tube_music"
  | "youtube_music"
  | "vk"
  | "vk_music"
  | "local";

interface PlatformIconProps {
  kind: PlatformKind | string;
  size?: number;
  className?: string;
  style?: CSSProperties;
  color?: string;
}

export function PlatformIcon({
  kind,
  size = 20,
  className = "",
  style = {},
  color,
}: PlatformIconProps) {
  const normKind = kind === "you_tube_music" ? "youtube_music" : kind;
  const svgStyle: CSSProperties = {
    display: "inline-block",
    verticalAlign: "middle",
    flexShrink: 0,
    color: color || "currentColor",
    ...style,
  };

  switch (normKind) {
    case "youtube_music":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <path d="M23.498 6.186a3.016 3.016 0 0 0-2.122-2.136C19.505 3.545 12 3.545 12 3.545s-7.505 0-9.377.505A3.017 3.017 0 0 0 .502 6.186C0 8.07 0 12 0 12s0 3.93.502 5.814a3.016 3.016 0 0 0 2.122 2.136c1.871.505 9.376.505 9.376.505s7.505 0 9.377-.505a3.015 3.015 0 0 0 2.122-2.136C24 15.93 24 12 24 12s0-3.93-.502-5.814zM9.545 15.568V8.432L15.818 12l-6.273 3.568z" />
        </svg>
      );

    case "spotify":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <path d="M12 0C5.373 0 0 5.373 0 12s5.373 12 12 12 12-5.373 12-12S18.627 0 12 0zm5.494 17.305a.75.75 0 0 1-1.03.248c-2.822-1.724-6.375-2.114-10.559-1.157a.748.748 0 0 1-.337-1.458c4.58-1.049 8.514-.606 11.678 1.337a.75.75 0 0 1 .248 1.03zm1.467-3.262a.936.936 0 0 1-1.288.308c-3.23-1.986-8.156-2.56-11.977-1.4a.938.938 0 0 1-.55-1.791c4.369-1.327 9.8-.686 13.507 1.595a.936.936 0 0 1 .308 1.288zm.126-3.41c-3.874-2.3-10.264-2.513-13.978-1.385a1.124 1.124 0 0 1-.65-2.152c4.27-1.296 11.33-1.045 15.795 1.606a1.125 1.125 0 0 1-1.167 1.931z" />
        </svg>
      );

    case "soundcloud":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <path d="M11.56 8.87V17h7.22c2.09 0 3.78-1.69 3.78-3.78 0-2.02-1.58-3.66-3.58-3.77-.38-2.61-2.63-4.62-5.34-4.62-1.01 0-1.95.28-2.76.77.29 1.05.5 2.16.68 3.27zm-1.89 8.13V9.75c-.24-1.07-.55-2.13-.93-3.13v10.38h.93zm-1.87 0v-8.9c-.28-.75-.62-1.46-1.01-2.1v11h1.01zm-1.88 0V8.75c-.32-.48-.68-.92-1.08-1.3v9.55h1.08zm-1.87 0v-7.3c-.35-.22-.72-.4-1.12-.52v7.82h1.12zm-1.87 0v-6.3c-.39-.02-.77.01-1.13.08v6.22h1.13zm-1.88 0v-5.2c-.38.16-.73.38-1.04.66v4.54h1.04zm-1.87 0v-3.48c-.4.43-.72.93-.94 1.49v1.99h.94z" />
        </svg>
      );

    case "yandex":
    case "yandex_music":
      return (
        <img
          src={yandexLogo}
          alt="Yandex Music"
          width={size}
          height={size}
          className={className}
          style={{
            width: size,
            height: size,
            objectFit: "contain",
            display: "inline-block",
            verticalAlign: "middle",
            flexShrink: 0,
            ...style,
          }}
        />
      );

    case "deezer":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <path d="M.693 10.024c.381 0 .693-1.256.693-2.807 0-1.55-.312-2.807-.693-2.807C.312 4.41 0 5.666 0 7.217s.312 2.808.693 2.808ZM21.038 1.56c-.364 0-.684.805-.91 2.096C19.765 1.446 19.184 0 18.526 0c-.78 0-1.464 2.036-1.784 5-.312-2.158-.788-3.536-1.325-3.536-.745 0-1.386 2.704-1.62 6.472-.442-1.932-1.083-3.145-1.793-3.145s-1.35 1.213-1.793 3.145c-.242-3.76-.874-6.463-1.628-6.463-.537 0-1.013 1.378-1.325 3.535C6.938 2.036 6.262 0 5.474 0c-.658 0-1.247 1.447-1.602 3.665-.217-1.291-.546-2.105-.91-2.105-.675 0-1.221 2.807-1.221 6.272 0 3.466.546 6.273 1.221 6.273.277 0 .537-.476.736-1.273.32 2.928.996 4.938 1.776 4.938.606 0 1.143-1.204 1.507-3.11.251 3.622.875 6.195 1.602 6.195.46 0 .875-1.023 1.187-2.677C10.142 21.6 11 24 12.004 24c1.005 0 1.863-2.4 2.235-5.822.312 1.654.727 2.677 1.186 2.677.728 0 1.352-2.573 1.603-6.195.364 1.906.9 3.11 1.507 3.11.78 0 1.455-2.01 1.775-4.938.208.797.46 1.273.737 1.273.675 0 1.22-2.807 1.22-6.273-.008-3.457-.553-6.272-1.23-6.272ZM23.307 10.024c.381 0 .693-1.256.693-2.807 0-1.55-.312-2.807-.693-2.807-.381 0-.693 1.256-.693 2.807s.312 2.808.693 2.808Z" />
        </svg>
      );

    case "vk":
    case "vk_music":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <path d="m9.489.004.729-.003h3.564l.73.003.914.01.433.007.418.011.403.014.388.016.374.021.36.025.345.03.333.033c1.74.196 2.933.616 3.833 1.516.9.9 1.32 2.092 1.516 3.833l.034.333.029.346.025.36.02.373.025.588.012.41.013.644.009.915.004.98-.001 3.313-.003.73-.01.914-.007.433-.011.418-.014.403-.016.388-.021.374-.025.36-.03.345-.033.333c-.196 1.74-.616 2.933-1.516 3.833-.9.9-2.092 1.32-3.833 1.516l-.333.034-.346.029-.36.025-.373.02-.588.025-.41.012-.644.013-.915.009-.98.004-3.313-.001-.73-.003-.914-.01-.433-.007-.418-.011-.403-.014-.388-.016-.374-.021-.36-.025-.345-.03-.333-.033c-1.74-.196-2.933-.616-3.833-1.516-.9-.9-1.32-2.092-1.516-3.833l-.034-.333-.029-.346-.025-.36-.02-.373-.025-.588-.012-.41-.013-.644-.009-.915-.004-.98.001-3.313.003-.73.01-.914.007-.433.011-.418.014-.403.016-.388.021-.374.025-.36.03-.345.033-.333c.196-1.74.616-2.933 1.516-3.833.9-.9 2.092-1.32 3.833-1.516l.333-.034.346-.029.36-.025.373-.02.588-.025.41-.012.644-.013.915-.009ZM6.79 7.3H4.05c.13 6.24 3.25 9.99 8.72 9.99h.31v-3.57c2.01.2 3.53 1.67 4.14 3.57h2.84c-.78-2.84-2.83-4.41-4.11-5.01 1.28-.74 3.08-2.54 3.51-4.98h-2.58c-.56 1.98-2.22 3.78-3.8 3.95V7.3H10.5v6.92c-1.6-.4-3.62-2.34-3.71-6.92Z" />
        </svg>
      );

    case "lyrics":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          style={svgStyle}
        >
          <path d="M21 15V6" />
          <path d="M18.5 18a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5Z" />
          <path d="M12 12H3" />
          <path d="M16 6H3" />
          <path d="M12 18H3" />
        </svg>
      );
    case "apple":
    case "apple_music":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <path d="M18.71 19.5c-.83 1.24-1.71 2.45-3.05 2.47-1.34.03-1.77-.79-3.29-.79-1.53 0-2 .77-3.27.82-1.31.05-2.3-1.32-3.14-2.53C4.25 17 2.94 12.45 4.7 9.39c.87-1.52 2.43-2.48 4.12-2.51 1.28-.02 2.5.87 3.29.87.78 0 2.26-1.07 3.81-.91.65.03 2.47.26 3.64 1.98-.09.06-2.17 1.28-2.15 3.81.03 3.02 2.65 4.03 2.68 4.04-.03.07-.42 1.44-1.38 2.83M15.97 4.95c.61-.74 1.02-1.76.91-2.79-.88.04-1.95.59-2.58 1.32-.55.64-.99 1.67-.86 2.67.98.08 1.92-.46 2.53-1.2z" />
        </svg>
      );

    case "local":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          style={svgStyle}
        >
          <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
        </svg>
      );

    default:
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="currentColor"
          className={className}
          style={svgStyle}
        >
          <circle cx="12" cy="12" r="10" />
        </svg>
      );
  }
}