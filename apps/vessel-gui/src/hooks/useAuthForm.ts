import { useState, useCallback, useMemo, useEffect, useRef } from "react";
import * as api from "../api/commands";
import type { CaptchaChallenge } from "../api/types";
import { formatAuthError } from "../components/auth/authUtils";

const CAPTCHA_TARGET_COUNT = 4;

export interface UseAuthFormOptions {
  onSuccess: (hasLocalData: boolean, isRegister: boolean) => void;
  onError?: (message: string) => void;
  requireCaptchaForLogin?: boolean;
}

export function useAuthForm({
  onSuccess,
  onError,
  requireCaptchaForLogin = false,
}: UseAuthFormOptions) {
  const [mode, setModeState] = useState<"login" | "register">("login");
  const [username, setUsername] = useState("");
  const [nickname, setNickname] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [loginNeedsCaptcha, setLoginNeedsCaptcha] = useState(requireCaptchaForLogin);
  const [challenge, setChallenge] = useState<CaptchaChallenge | null>(null);
  const [captchaLoading, setCaptchaLoading] = useState(false);
  const [captchaError, setCaptchaError] = useState<string | null>(null);
  const [selectedClicks, setSelectedClicks] = useState<number[]>([]);

  const mountedRef = useRef(true);
  const submittingRef = useRef(false);
  const captchaAttemptedRef = useRef(false);
  const captchaReqIdRef = useRef(0);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const captchaVisible = mode === "register" || loginNeedsCaptcha;

  const fetchCaptcha = useCallback(async () => {
    const reqId = ++captchaReqIdRef.current;
    captchaAttemptedRef.current = true;
    setCaptchaLoading(true);
    setCaptchaError(null);
    setSelectedClicks([]);
    try {
      const next = await api.authGetCaptcha();
      if (!mountedRef.current || captchaReqIdRef.current !== reqId) return;
      setChallenge(next);
    } catch (err) {
      console.error("Captcha load error", err);
      if (!mountedRef.current || captchaReqIdRef.current !== reqId) return;
      setChallenge(null);
      setCaptchaError("Не удалось загрузить проверку безопасности");
    } finally {
      if (mountedRef.current && captchaReqIdRef.current === reqId) {
        setCaptchaLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    if (!captchaVisible) {
      captchaAttemptedRef.current = false;
      setCaptchaError(null);
      return;
    }
    if (!challenge && !captchaLoading && !captchaAttemptedRef.current) {
      void fetchCaptcha();
    }
  }, [captchaVisible, challenge, captchaLoading, fetchCaptcha]);

  const setMode = useCallback((newMode: "login" | "register") => {
    setModeState(newMode);
    setErrorMsg(null);
    setSelectedClicks([]);
  }, []);

  const toggleMode = useCallback(() => {
    setModeState((prev) => (prev === "login" ? "register" : "login"));
    setErrorMsg(null);
    setSelectedClicks([]);
  }, []);

  const toggleShowPassword = useCallback(() => {
    setShowPassword((prev) => !prev);
  }, []);

  const requiredClicks = challenge?.targets?.length || CAPTCHA_TARGET_COUNT;

  const handleSymbolClick = useCallback(
    (itemId: number) => {
      setSelectedClicks((prev) => {
        const existing = prev.indexOf(itemId);
        if (existing !== -1) {
          return prev.filter((id) => id !== itemId);
        }
        if (prev.length >= requiredClicks) {
          return prev;
        }
        return [...prev, itemId];
      });
    },
    [requiredClicks],
  );

  const handleResetClicks = useCallback(() => {
    setSelectedClicks([]);
  }, []);

  const isCaptchaSolved =
    !captchaVisible || (challenge !== null && selectedClicks.length === requiredClicks);

  const canSubmit = useMemo(() => {
    const hasUser = username.trim().length > 0;
    const hasPass = password.length >= 8;
    return hasUser && hasPass && isCaptchaSolved && !loading;
  }, [username, password, isCaptchaSolved, loading]);

  const handleSubmit = async (e?: React.FormEvent): Promise<boolean> => {
    if (e) e.preventDefault();
    if (submittingRef.current) return false;
    setErrorMsg(null);

    const cleanUsername = username.trim().replace(/^@+/, "");
    if (!cleanUsername) {
      setErrorMsg("Введите имя пользователя");
      return false;
    }

    if (!password || password.length < 8) {
      setErrorMsg("Пароль должен содержать не менее 8 символов");
      return false;
    }

    if (captchaVisible) {
      if (!challenge) {
        const msg = "Загрузите проверку безопасности и повторите попытку";
        setErrorMsg(msg);
        onError?.(msg);
        void fetchCaptcha();
        return false;
      }
      if (selectedClicks.length !== requiredClicks) {
        const msg = `Выберите ${requiredClicks} символа в нужном порядке`;
        setErrorMsg(msg);
        onError?.(msg);
        return false;
      }
    }

    submittingRef.current = true;
    setLoading(true);
    let consumedCaptcha = false;
    try {
      if (mode === "register") {
        consumedCaptcha = true;
        const res = await api.authRegister({
          username: cleanUsername,
          password,
          captcha_id: challenge?.id ?? "",
          captcha_clicks: selectedClicks,
        });
        const cleanNickname = nickname.trim();
        if (cleanNickname) {
          await api.authUpdateProfile({ display_name: cleanNickname }).catch(() => {});
        }
        if (mountedRef.current) setPassword("");
        onSuccess(res.has_local_data, true);
      } else {
        const sendCaptcha = loginNeedsCaptcha && challenge !== null;
        consumedCaptcha = sendCaptcha;
        const res = await api.authLogin({
          username: cleanUsername,
          password,
          ...(sendCaptcha
            ? { captcha_id: challenge.id, captcha_clicks: selectedClicks }
            : {}),
        });
        if (mountedRef.current) setPassword("");
        onSuccess(res.has_local_data, false);
      }
      return true;
    } catch (err: unknown) {
      console.error("Auth error", err);
      if (!mountedRef.current) return false;
      const raw = (err instanceof Error ? err.message : String(err ?? "")).toLowerCase();
      if (
        mode === "login" &&
        (raw.includes("капч") || raw.includes("captcha") || raw.includes("проверка безопасности"))
      ) {
        setLoginNeedsCaptcha(true);
        void fetchCaptcha();
      } else if (consumedCaptcha) {
        void fetchCaptcha();
      }
      const msg = formatAuthError(err, mode);
      setErrorMsg(msg);
      onError?.(msg);
      return false;
    } finally {
      submittingRef.current = false;
      if (mountedRef.current) setLoading(false);
    }
  };

  return {
    mode,
    setMode,
    toggleMode,
    username,
    setUsername,
    nickname,
    setNickname,
    password,
    setPassword,
    showPassword,
    setShowPassword,
    toggleShowPassword,
    loading,
    errorMsg,
    setErrorMsg,
    canSubmit,
    handleSubmit,
    captchaVisible,
    captchaLoading,
    captchaError,
    challenge,
    selectedClicks,
    fetchCaptcha,
    handleSymbolClick,
    handleResetClicks,
    isCaptchaSolved,
  };
}
