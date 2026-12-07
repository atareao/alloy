import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { ConfigProvider } from "antd";
import LoginScreen from "./components/LoginScreen";

function Wrapper({ children }: { children: React.ReactNode }) {
  return <ConfigProvider>{children}</ConfigProvider>;
}

describe("LoginScreen", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    // Mock window.location.href
    Object.defineProperty(window, "location", {
      value: { href: "" },
      writable: true,
    });
  });

  it("renders login button", () => {
    render(
      <Wrapper>
        <LoginScreen />
      </Wrapper>,
    );

    expect(screen.getByText("Alloy")).toBeInTheDocument();
    expect(screen.getByText("Iniciar sesión con OIDC")).toBeInTheDocument();
  });

  it("redirects to OIDC login on button click", () => {
    render(
      <Wrapper>
        <LoginScreen />
      </Wrapper>,
    );

    fireEvent.click(screen.getByText("Iniciar sesión con OIDC"));

    expect(window.location.href).toBe("/api/auth/login");
  });

  it("applies the themed page background to the outer container", () => {
    render(
      <Wrapper>
        <LoginScreen />
      </Wrapper>,
    );

    // Walk up from the description text to the outermost container
    // rendered by LoginScreen (the one that paints the page background).
    const text = screen.getByText(
      "Inicia sesión con tu proveedor OIDC para acceder al dashboard",
    );
    let outer: HTMLElement | null = text.parentElement;
    while (outer && outer.style.background !== "var(--ant-color-bg-base)") {
      outer = outer.parentElement;
    }

    expect(outer).not.toBeNull();
    expect(outer?.style.background).toBe("var(--ant-color-bg-base)");
    expect(outer?.style.minHeight).toBe("100vh");
  });
});
