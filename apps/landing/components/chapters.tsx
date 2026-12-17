"use client"

import { useRef, useEffect, useState, type ReactNode } from "react"
import { Button } from "@sayla/ui/components/button"
import {
  AudioLines,
  Monitor,
  ChartPie,
  ShoppingBag,
  ArrowDown,
  Search,
  Check,
  Plus,
  RotateCcw,
  Box,
  CreditCard,
  PackageCheck,
  ChartNoAxesCombined,
  ReceiptText,
  PackageOpen,
  Truck,
} from "lucide-react"
import type { Lang, Text } from "@/lib/site"
const titles = ["Flow", "Till", "Office", "Shop"]
const routes = ["demo", "till", "office", "shop", "solutions"]
const icons = [AudioLines, Monitor, ChartPie, ShoppingBag]

function Visual({
  id,
  pose,
  lang = "en",
  children,
}: {
  id: number
  pose: number
  lang?: Lang
  children?: ReactNode
}) {
  const art = (
    <>
      <picture aria-hidden="true">
        <img
          loading="lazy"
          alt=""
          src={
            "/assets/chapter-" +
            id +
            (lang === "en" ? "" : "-" + lang) +
            (id && pose ? "-active" : "") +
            ".svg"
          }
        />
      </picture>
      <canvas aria-hidden="true" data-pose={pose} />
    </>
  )
  return (
    <div className="module-scene">
      {id === 0 ? (
        <div className="flow-field">
          {art}
          <span className="flow-bars" aria-hidden="true" key={pose}>
            {[12, 21, 36, 17, 51, 72, 45, 24, 38, 19, 12].map((h, i) => (
              <i
                key={i}
                style={{ height: h + "%", animationDelay: i * 48 + "ms" }}
              />
            ))}
          </span>
        </div>
      ) : (
        art
      )}
      {children}
    </div>
  )
}

export function Chapters({ t, lang }: { t: Text; lang: Lang }) {
  const root = useRef<HTMLDivElement>(null)
  const [paid, pay] = useState(false)
  const [split, separate] = useState(false)
  const [bag, pack] = useState(false)
  const l = (en: string, nl: string, sw: string) => ({ en, nl, sw })[lang]
  const price = (value: number) =>
    new Intl.NumberFormat(lang, { style: "currency", currency: "EUR" }).format(
      value
    )
  useEffect(() => {
    let dispose: (() => void) | undefined
    let closed = false
    import("../graphics/chapters")
      .then(({ attachChapters }) => {
        if (!closed && root.current)
          dispose = attachChapters(root.current, lang)
      })
      .catch((error) => console.warn("Sayla 3D fallback", error))
    return () => {
      closed = true
      dispose?.()
    }
  }, [lang])
  function chapter(
    i: number,
    title: ReactNode,
    lead: string,
    tools: ReactNode,
    visual: ReactNode
  ) {
    const Icon = icons[i]!
    return (
      <section
        id={routes[i]}
        className="chapter"
        tabIndex={-1}
        aria-labelledby={routes[i] + "-name " + routes[i] + "-title"}
      >
        <div className="chapter-inner">
          <div className="chapter-name">
            <Icon aria-hidden="true" />
            <strong id={routes[i] + "-name"}>Sayla {titles[i]}</strong>{" "}
            <span>{t.sample}</span>
          </div>
          <div className="chapter-copy">
            <h2 id={routes[i] + "-title"}>{title}</h2>
            <p>{lead}</p>
          </div>
          <div className="chapter-action">{tools}</div>
          {visual}
          <div className="chapter-bottom">
            {(i === 0 || i === 3) && (
              <div className="journey">
                <span>0{i + 1}</span>
                {titles.map((name, j) => (
                  <a
                    key={name}
                    href={"#" + routes[j]}
                    aria-label={"Sayla " + name}
                    aria-current={i === j ? "step" : undefined}
                  >
                    {name}
                  </a>
                ))}
                <span>04</span>
              </div>
            )}
            <a className="chapter-next" href={"#" + routes[i + 1]}>
              {i < 3 ? "Sayla " + titles[i + 1] : t.sectors}
              <ArrowDown />
            </a>
          </div>
        </div>
      </section>
    )
  }

  const [index, choose] = useState(0)
  const [step, set] = useState<"answer" | "review" | "done">("answer")
  const action = useRef<HTMLButtonElement>(null)
  const [prompt, a, p, item] = t.prompts[index]!
  function change(next: typeof step) {
    set(next)
    requestAnimationFrame(() => action.current?.focus({ preventScroll: true }))
  }
  const topics = [
    l("Check stock", "Voorraad", "Angalia bidhaa"),
    l("Track order", "Bestelling", "Fuatilia oda"),
    l("See sales", "Verkoop", "Ona mauzo"),
  ]
  const TopicIcon = [Box, Truck, ChartNoAxesCombined][index]!
  const choices = (
    <div className="choices" role="group" aria-label={t.choose}>
      {topics.map((label, i) => {
        const Icon = [Search, Truck, ChartNoAxesCombined][i]!
        return (
          <Button
            key={label}
            variant="ghost"
            aria-pressed={index === i}
            onClick={() => {
              choose(i)
              set("answer")
            }}
          >
            <Icon />
            {label}
          </Button>
        )
      })}
    </div>
  )
  const panel = (
    <>
      <div className="example" data-step={step}>
        <div role="status" aria-live="polite" aria-atomic="true">
          <div key={index + step} className="flow-result">
            {step === "answer" ? (
              <>
                <span className="sr-only">{prompt}</span>
                <div className="item">
                  <TopicIcon />
                  <div>
                    <b>{item}</b>
                    <p>
                      {a} · {p}
                    </p>
                  </div>
                </div>
              </>
            ) : step === "review" ? (
              <>
                <p className="review-heading">{t.review}</p>
                <b>{t.summary}</b>
                <p className="notice">{t.warn}</p>
              </>
            ) : (
              <>
                <p className="review-heading">
                  <Check />
                  {t.saved}
                </p>
                <p>{t.done}</p>
              </>
            )}
          </div>
        </div>
        <div className="panel-footer">
          {step === "answer" ? (
            <Button
              ref={action}
              onClick={() => {
                choose(0)
                change("review")
              }}
            >
              <Plus />
              {t.make}
            </Button>
          ) : step === "review" ? (
            <>
              <Button ref={action} onClick={() => change("done")}>
                {t.save}
                <Check />
              </Button>
              <Button variant="ghost" onClick={() => change("answer")}>
                {t.cancel}
              </Button>
            </>
          ) : (
            <Button ref={action} onClick={() => change("answer")}>
              <RotateCcw />
              {t.reset}
            </Button>
          )}
        </div>
      </div>
    </>
  )
  return (
    <div id="products" ref={root}>
      {chapter(
        0,
        <span key={prompt}>{prompt}</span>,
        l(
          "Ask Flow by voice or text. Try a sample question.",
          "Stel je vraag met je stem of via tekst. Kies een voorbeeld.",
          "Uliza Flow kwa sauti au maandishi. Chagua swali la mfano."
        ),
        choices,
        <Visual
          id={0}
          pose={step === "review" ? 3 : step === "done" ? 4 : index}
        >
          {panel}
        </Visual>
      )}
      <div className="enterprise">
        {chapter(
          1,
          l("Ring up the sale.", "Reken af.", "Pokea malipo."),
          l(
            "The customer adds a tote. Ring up both items together.",
            "De klant kiest ook een tas. Reken beide artikelen samen af.",
            "Mteja anaongeza mkoba. Lipisha bidhaa zote mbili pamoja."
          ),
          <>
            <div className="basket-lines">
              <div>
                <span>{t.prompts[0]![3]}</span>
                <b>{price(89)}</b>
              </div>
              <div>
                <span>
                  {l("Canvas tote", "Canvas tas", "Mkoba wa turubai")}
                </span>
                <b>{price(18)}</b>
              </div>
            </div>
            <Button
              className="pay-sale"
              aria-pressed={paid}
              onClick={() => pay(!paid)}
            >
              {paid ? (
                <>
                  <RotateCcw />
                  {t.reset}
                </>
              ) : (
                <>
                  <CreditCard />
                  {l(
                    "Simulate payment",
                    "Simuleer betaling",
                    "Jaribu malipo"
                  )}{" "}
                  · {price(107)}
                </>
              )}
            </Button>
          </>,
          <Visual id={1} pose={+paid} lang={lang}>
            <div className="visual-signal" role="status">
              {paid ? (
                <>
                  <Check />
                  {l("Paid", "Betaald", "Imelipwa")} · {price(107)}
                </>
              ) : (
                <>
                  <ReceiptText />
                  {l("2 items", "2 artikelen", "Bidhaa 2")} · {price(107)}
                </>
              )}
            </div>
          </Visual>
        )}
        {chapter(
          2,
          l("See the whole day.", "De dag in beeld.", "Angalia mauzo ya siku."),
          l(
            "That’s 12 jackets sold today. See where customers bought them.",
            "Vandaag zijn er 12 jasjes verkocht. Bekijk de verkoop per kanaal.",
            "Leo umeuza makoti 12. Ona wateja walikonunua kila koti."
          ),
          <>
            <div className="breakdown" aria-live="polite">
              <div>
                <b>8</b>
                <span>{l("In store", "In de winkel", "Dukani")}</span>
              </div>
              <div>
                <b>4</b>
                <span>{l("Online", "Online", "Mtandaoni")}</span>
              </div>
            </div>
            <Button
              className="split"
              aria-pressed={split}
              onClick={() => separate(!split)}
            >
              <ChartNoAxesCombined />
              {split
                ? l("Combine sales", "Samenvoegen", "Unganisha mauzo")
                : l(
                    "Split by channel",
                    "Splits per kanaal",
                    "Tenga kwa njia ya mauzo"
                  )}
            </Button>
          </>,
          <Visual id={2} pose={+split}>
            <div className="sales-total" role="status">
              <b>{split ? "8 + 4" : "12"}</b>
              <span>
                {l("Jackets sold", "Jasjes verkocht", "Makoti yaliyouzwa")}
              </span>
            </div>
          </Visual>
        )}
      </div>
      {chapter(
        3,
        l(
          "From bag to box.",
          "Van mandje tot pakket.",
          "Kutoka kikapuni hadi kwenye kifurushi."
        ),
        l(
          "One of those four online sales was order #1042. Pack it for shipping.",
          "Een van die vier online bestellingen is #1042. Volg het jasje van de Sayla-webshop naar de inpaktafel.",
          "Moja kati ya oda nne za mtandaoni ni #1042. Fuata koti kutoka duka la Sayla hadi linapofungashwa."
        ),
        <>
          <div className="store-basket">
            <div className="shop-title">
              <img src="/icon.svg" alt="" /> Sayla Shop
              <span>
                <ShoppingBag aria-hidden="true" size={17} /> 1
              </span>
            </div>
            <div className="shop-name">
              <i aria-hidden="true" />
              {t.prompts[0]![3]}
              <b>{price(89)}</b>
            </div>
          </div>
          <Button className="bag" aria-pressed={bag} onClick={() => pack(!bag)}>
            {bag ? (
              <>
                <PackageOpen />
                {l("View product", "Bekijk product", "Tazama bidhaa")}
              </>
            ) : (
              <>
                <PackageCheck />
                {l(
                  "Pack order #1042",
                  "Pak bestelling #1042 in",
                  "Fungasha oda #1042"
                )}
              </>
            )}
          </Button>
        </>,
        <Visual id={3} pose={+bag}>
          <div className="visual-signal" role="status">
            {bag ? (
              <>
                <Truck />
                #1042 · {t.prompts[1]![1]}
              </>
            ) : (
              <>
                <ShoppingBag />
                {l("Online order", "Webbestelling", "Oda ya mtandaoni")} #1042
              </>
            )}
          </div>
        </Visual>
      )}
    </div>
  )
}
