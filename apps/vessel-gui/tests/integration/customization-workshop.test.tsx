import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { STORAGE_KEYS } from "../../src/lib/storageKeys";
import { emitAppEvent } from "../../src/lib/appEvents";

const mockSaveCustomization = vi.fn().mockResolvedValue(undefined);
const mockGetCustomization = vi.fn().mockResolvedValue(null);
const mockGetUserPresets = vi.fn().mockResolvedValue([]);
const mockWindowSetZoom = vi.fn().mockResolvedValue(undefined);
const mockSetEqualizer = vi.fn().mockResolvedValue(48000);
const mockSetAudioPreamp = vi.fn().mockResolvedValue(undefined);
const mockSetPlaybackSpeed = vi.fn().mockResolvedValue(undefined);
const mockWorkshopList = vi.fn();
const mockWorkshopInstall = vi.fn();
const mockWorkshopUninstall = vi.fn();
const mockWorkshopDownloadWallpaper = vi.fn();
const mockWorkshopRemoveLocalWallpaper = vi.fn().mockResolvedValue(undefined);

vi.mock("../../src/api/commands", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../src/api/commands")>();
  return {
    ...actual,
    saveCustomization: (...args: unknown[]) => mockSaveCustomization(...args),
    getCustomization: (...args: unknown[]) => mockGetCustomization(...args),
    getUserPresets: (...args: unknown[]) => mockGetUserPresets(...args),
    windowSetZoom: (...args: unknown[]) => mockWindowSetZoom(...args),
    setEqualizer: (...args: unknown[]) => mockSetEqualizer(...args),
    setAudioPreamp: (...args: unknown[]) => mockSetAudioPreamp(...args),
    setPlaybackSpeed: (...args: unknown[]) => mockSetPlaybackSpeed(...args),
    workshopList: (...args: unknown[]) => mockWorkshopList(...args),
    workshopInstall: (...args: unknown[]) => mockWorkshopInstall(...args),
    workshopUninstall: (...args: unknown[]) => mockWorkshopUninstall(...args),
    workshopDownloadWallpaper: (...args: unknown[]) => mockWorkshopDownloadWallpaper(...args),
    workshopRemoveLocalWallpaper: (...args: unknown[]) => mockWorkshopRemoveLocalWallpaper(...args),
  };
});

const mockShowToast = vi.fn();
vi.mock("../../src/store", () => ({
  useEntryState: (_name: string, initial: unknown) => [initial, vi.fn()],
  useNavigation: () => ({ navigateTo: vi.fn() }),
  useSession: () => ({
    accountState: { kind: "authenticated", user_id: "u1", username: "tester" },
    lang: "ru",
    serverOffline: false,
  }),
  useToastActions: () => ({ showToast: mockShowToast, dismissToast: vi.fn() }),
}));

import {
  CustomizationProvider,
  DEFAULT_CUSTOMIZATION,
  useCustomization,
  type CustomizationConfig,
  type ThemePreset,
} from "../../src/customization/CustomizationContext";
import {
  clearBackupSnapshot,
  loadBackupSnapshot,
  restoreLocalSnapshot,
  saveBackupIfMissing,
} from "../../src/pages/workshop/workshopApply";
import { Workshop } from "../../src/pages/Workshop";

const TEST_PREVIEW_PRESET: ThemePreset = {
  id: "c1-preview-preset",
  name: "C1 Preview",
  desc: "Preview preset",
  themeMode: "custom",
  accentColor: "#ff00aa",
  secondaryColor: "#00aaff",
  appBgColor: "#111111",
  sidebarBgColor: "#141414",
  playerBgColor: "#181818",
  cardBgColor: "#202020",
  textColor: "#ffffff",
  glassMode: true,
  glassOpacity: 60,
  borderRadius: "round",
};

function SliderHarness() {
  const { config, updateThemeDirectly, replaceConfig, startPreview, cancelPreview, isPreviewActive } =
    useCustomization();
  return (
    <div>
      <span data-testid="blur">{config.theme.wallpaperBlur}</span>
      <span data-testid="accent">{config.theme.accentColor}</span>
      <span data-testid="previewing">{String(isPreviewActive)}</span>
      <button
        data-testid="drag-blur"
        onClick={() => {
          updateThemeDirectly({ wallpaperBlur: 5 });
          updateThemeDirectly({ wallpaperBlur: 12 });
          updateThemeDirectly({ wallpaperBlur: 24 });
          updateThemeDirectly({ wallpaperBlur: 30 });
        }}
      >
        Drag
      </button>
      <button
        data-testid="replace-now"
        onClick={() => {
          const next: CustomizationConfig = {
            ...DEFAULT_CUSTOMIZATION,
            theme: {
              ...DEFAULT_CUSTOMIZATION.theme,
              accentColor: "#22c55e",
              wallpaperBlur: 0,
            },
          };
          replaceConfig(next, true);
        }}
      >
        Replace
      </button>
      <button data-testid="start-preview" onClick={() => startPreview(TEST_PREVIEW_PRESET)}>
        Preview
      </button>
      <button data-testid="cancel-preview" onClick={() => cancelPreview()}>
        Cancel Preview
      </button>
    </div>
  );
}

describe("CustomizationProvider & workshopApply integration", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    mockSaveCustomization.mockClear();
    mockGetCustomization.mockResolvedValue(null);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("coalesces rapid slider drags into a single debounced IPC call", async () => {
    render(
      <CustomizationProvider>
        <SliderHarness />
      </CustomizationProvider>,
    );

    act(() => {
      screen.getByTestId("drag-blur").click();
    });

    expect(screen.getByTestId("blur")).toHaveTextContent("30");
    expect(mockSaveCustomization).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(300);
    });

    expect(mockSaveCustomization).toHaveBeenCalledTimes(1);
    const savedArg = mockSaveCustomization.mock.calls[0][0] as CustomizationConfig;
    expect(savedArg.theme.wallpaperBlur).toBe(30);
  });

  it("cancels pending debounced save when replaceConfig executes (P1-5 regression guard)", () => {
    render(
      <CustomizationProvider>
        <SliderHarness />
      </CustomizationProvider>,
    );

    act(() => {
      screen.getByTestId("drag-blur").click();
      screen.getByTestId("replace-now").click();
    });

    expect(screen.getByTestId("accent")).toHaveTextContent("#22c55e");
    expect(screen.getByTestId("blur")).toHaveTextContent("0");
    expect(mockSaveCustomization).toHaveBeenCalledTimes(1);

    // Advancing past the 200ms debounce window must NOT fire a stale second write
    act(() => {
      vi.advanceTimersByTime(500);
    });

    expect(mockSaveCustomization).toHaveBeenCalledTimes(1);
    const persisted = JSON.parse(localStorage.getItem(STORAGE_KEYS.CUSTOMIZATION) || "{}") as CustomizationConfig;
    expect(persisted.theme.accentColor).toBe("#22c55e");
    expect(persisted.theme.wallpaperBlur).toBe(0);
  });

  it("captures and restores workshop backup snapshot cleanly", () => {
    localStorage.setItem(STORAGE_KEYS.SCALE, "115");
    localStorage.setItem(STORAGE_KEYS.FONT, "Manrope");

    const original: CustomizationConfig = {
      ...DEFAULT_CUSTOMIZATION,
      theme: { ...DEFAULT_CUSTOMIZATION.theme, accentColor: "#ff5500" },
    };

    saveBackupIfMissing(original);
    const snap = loadBackupSnapshot();
    expect(snap).not.toBeNull();
    expect(snap?.scale).toBe(115);
    expect(snap?.font).toBe("Manrope");
    expect(snap?.config.theme.accentColor).toBe("#ff5500");

    const replaceSpy = vi.fn();
    restoreLocalSnapshot(snap!, replaceSpy, true);
    expect(replaceSpy).toHaveBeenCalledTimes(1);
    expect(localStorage.getItem(STORAGE_KEYS.SCALE)).toBe("115");
    expect(localStorage.getItem(STORAGE_KEYS.FONT)).toBe("Manrope");

    clearBackupSnapshot();
    expect(loadBackupSnapshot()).toBeNull();
  });

  it("keeps theme preview transient without writing IPC/localStorage and cancels debounce on account switch (C1-1)", () => {
    localStorage.removeItem(STORAGE_KEYS.CUSTOMIZATION);

    render(
      <CustomizationProvider>
        <SliderHarness />
      </CustomizationProvider>,
    );

    const initialAccent = screen.getByTestId("accent").textContent;

    act(() => {
      screen.getByTestId("start-preview").click();
    });

    expect(screen.getByTestId("previewing")).toHaveTextContent("true");
    expect(screen.getByTestId("accent")).toHaveTextContent("#ff00aa");

    act(() => {
      vi.advanceTimersByTime(500);
    });

    // Preview must NEVER persist to IPC or localStorage
    expect(mockSaveCustomization).not.toHaveBeenCalled();
    expect(localStorage.getItem(STORAGE_KEYS.CUSTOMIZATION)).toBeNull();

    act(() => {
      screen.getByTestId("cancel-preview").click();
    });

    expect(screen.getByTestId("previewing")).toHaveTextContent("false");
    expect(screen.getByTestId("accent")).toHaveTextContent(initialAccent!);
    expect(mockSaveCustomization).not.toHaveBeenCalled();

    // Pending debounced save must be cancelled when account changes
    act(() => {
      screen.getByTestId("drag-blur").click();
      window.dispatchEvent(new Event("vessel:account-changed"));
      vi.advanceTimersByTime(500);
    });

    expect(mockSaveCustomization).not.toHaveBeenCalled();
  });

  it("clears active theme preview when cloud settings arrive (D4-1)", () => {
    render(
      <CustomizationProvider>
        <SliderHarness />
      </CustomizationProvider>,
    );

    act(() => {
      screen.getByTestId("start-preview").click();
    });
    expect(screen.getByTestId("previewing")).toHaveTextContent("true");

    act(() => {
      emitAppEvent("vessel:cloud-settings-synced", {
        schema_version: 2,
        customization: {
          ...DEFAULT_CUSTOMIZATION,
          theme: { ...DEFAULT_CUSTOMIZATION.theme, accentColor: "#00cc88" },
        },
      });
    });

    expect(screen.getByTestId("previewing")).toHaveTextContent("false");
  });

  it("mounts real Workshop.tsx and keeps handleInstall atomic when server rejects (D4-1 / D4-3)", async () => {
    vi.useRealTimers();
    mockShowToast.mockClear();
    mockSaveCustomization.mockClear();
    mockWorkshopDownloadWallpaper.mockClear();
    mockWorkshopInstall.mockRejectedValueOnce(new Error("503 Server Busy"));
    mockWorkshopList.mockResolvedValue({
      items: [
        {
          id: "ws-item-1",
          kind: "wallpaper",
          title: "Atomic Sky",
          description: "Sky wallpaper",
          author_id: "u2",
          author_username: "creator",
          author_display_name: "Creator",
          wallpaper_media_id: "a".repeat(64) + ".png",
          preview_media_ids: [],
          payload: { wallpaperBlur: 8, wallpaperDim: 20 },
          downloads_count: 10,
          installed: false,
          created_at_ms: 1700000000000,
          updated_at_ms: 1700000000000,
        },
      ],
      total: 1,
      has_more: false,
    });

    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <CustomizationProvider>
          <Workshop />
        </CustomizationProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Atomic Sky")).toBeTruthy();
    });

    const installBtn = screen.getByRole("button", { name: "Установить" });
    await act(async () => {
      fireEvent.click(installBtn);
    });

    await waitFor(() => {
      expect(mockWorkshopInstall).toHaveBeenCalledWith("ws-item-1");
    });
    // Because workshopInstall rejected BEFORE local apply, wallpaper download & local customization save MUST NOT have run!
    expect(mockWorkshopDownloadWallpaper).not.toHaveBeenCalled();
    expect(mockSaveCustomization).not.toHaveBeenCalled();
  });
});
