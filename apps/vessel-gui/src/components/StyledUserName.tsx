import { isValidHexColor, profileAccentCssVar, profileNameClassNames } from "../lib/profileStyle";

export interface StyledNameUser {
  display_name?: string | null;
  username: string;
  nick_color?: string | null;
  name_font?: string | null;
  name_effect?: string | null;
}

/**
 * Рендерит ник пользователя с его выбранным шрифтом, цветом и эффектом
 * в Слушателях, Друзьях, Комнатах и Профиле.
 */
export function StyledUserName({
  user,
  className,
}: {
  user: StyledNameUser;
  className?: string;
}) {
  const label = user.display_name?.trim() || user.username;
  const hasAccent = isValidHexColor(user.nick_color);
  const styleClasses = profileNameClassNames(user.name_font, user.name_effect, hasAccent);
  const combined = className ? `${className} ${styleClasses}` : styleClasses;

  return (
    <span className={combined} style={profileAccentCssVar(user.nick_color)}>
      {label}
    </span>
  );
}
