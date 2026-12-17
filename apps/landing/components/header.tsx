"use client"
import { useState, useRef, useEffect, type ReactNode } from "react"
import { ThemeToggle } from "@sayla/ui/components/theme-toggle"
import { ArrowUpRight, ChevronDown, Globe2, Menu, X, Check } from "lucide-react"
import {
  languages,
  products,
  names,
  paths,
  type Lang,
  type Page,
  type Text,
} from "@/lib/site"
import { Logo, icons, primary } from "./brand"
export function Header({ lang, page, t }: { lang: Lang; page: Page; t: Text }) {
  const [menu, show] = useState("")
  const header = useRef<HTMLElement>(null)
  const here = paths[lang]
  const home = page === "home" ? "" : here.home
  useEffect(() => {
    const out = (e: Event) => {
      if (header.current && !e.composedPath().includes(header.current)) show("")
    }
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape" && menu) {
        header.current
          ?.querySelector<HTMLButtonElement>("[aria-expanded=true]")
          ?.focus()
        show("")
      }
    }
    document.addEventListener("click", out)
    document.addEventListener("focusin", out)
    document.addEventListener("keydown", esc)
    return () => {
      document.removeEventListener("click", out)
      document.removeEventListener("focusin", out)
      document.removeEventListener("keydown", esc)
    }
  }, [menu])
  function toggle(id: string) {
    return {
      "aria-expanded": menu === id,
      "aria-controls": id,
      onClick: () => show(menu === id ? "" : id),
    }
  }
  function popup(id: string, content: ReactNode) {
    return (
      <div id={id} hidden={menu !== id} className="popover">
        {content}
      </div>
    )
  }
  const productLinks = products.map((id, i) => {
    const Icon = icons[id]
    return (
      <a key={id} href={here[id]}>
        <Icon size={18} />
        {names[id]}
        <small>{t.labels[i]}</small>
      </a>
    )
  })
  const resources = (
    <>
      <a href={home + "#demo"}>{t.work}</a>
      <a href={home + "#office"}>Sayla Office</a>
      <a href={here.api}>{t.integration}</a>
      <a href={home + "#questions"}>{t.faq}</a>
      <a href={home + "#contact"}>{t.contact}</a>
    </>
  )
  const topics = (
    <>
      <a href={home + "#solutions"}>{t.solutions}</a>
      <a href={home + "#glass"}>Sayla Glass</a>
    </>
  )
  return (
    <header
      ref={header}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest("a")) show("")
      }}
    >
      <a href="#main" className="skip">
        {t.skip}
      </a>
      <div className="wrap bar">
        <Logo home={here.home} />
        <nav aria-label={t.nav} className="wide">
          <div className="dropdown">
            <button {...toggle("product-nav")}>
              {t.products}
              <ChevronDown />
            </button>
            {popup("product-nav", productLinks)}
          </div>
          {topics}
          <div className="dropdown">
            <button {...toggle("resources-nav")}>
              {t.resources}
              <ChevronDown />
            </button>
            {popup("resources-nav", resources)}
          </div>
        </nav>
        <div className="tools">
          <div className="dropdown">
            <button
              {...toggle("languages")}
              className="locale"
              aria-label={languages[lang]}
            >
              <Globe2 />
              {lang.toUpperCase()}
              <ChevronDown />
            </button>
            {popup(
              "languages",
              (Object.keys(languages) as Lang[]).map((l) => (
                <a
                  lang={l}
                  key={l}
                  hrefLang={l}
                  aria-current={l === lang ? "page" : undefined}
                  href={paths[l][page]}
                >
                  {languages[l]}
                  {l === lang && <Check size={15} />}
                </a>
              ))
            )}
          </div>
          <ThemeToggle label={t.theme} className="theme" />
          <a href="#contact" className={primary}>
            {t.demo}
            <ArrowUpRight />
          </a>
          <button
            aria-label={menu === "mobile" ? t.close : t.nav}
            className="mobile-toggle"
            {...toggle("mobile")}
          >
            {menu === "mobile" ? <X /> : <Menu />}
          </button>
        </div>
        {popup(
          "mobile",
          <>
            {productLinks}
            <hr />
            {topics}
            {resources}
          </>
        )}
      </div>
    </header>
  )
}
