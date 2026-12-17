import { notFound } from "next/navigation"
import { headers } from "next/headers"
import { setRequestLocale } from "next-intl/server"
import {
  Tabs,
  TabsList,
  TabsTrigger,
  TabsContent,
} from "@sayla/ui/components/tabs"
import {
  ArrowUpRight,
  ArrowRight,
  ArrowLeft,
  ChevronRight,
  Plus,
  ShieldCheck,
  Mail,
} from "lucide-react"
import { Header } from "./header"
import { Journey } from "./journey"
import { IntegrationGuide } from "./integration-guide"
import { Logo, icons, primary } from "./brand"
import {
  products,
  paths,
  names,
  appLinks,
  type Product,
  type Page,
  type Lang,
  type Text,
  contactEmail,
} from "@/lib/site"
import en from "@/messages/en.json"
import nl from "@/messages/nl.json"
import sw from "@/messages/sw.json"
import { noindex, pageMetadata, structuredData } from "@/lib/seo"
const messages = { en, nl, sw }
type Context = { lang: Lang; page: Page; t: Text; guides: typeof en.product }
const photos = ["retail", "distribution", "independent", "wholesale"]

function Products({ t, lang, page }: Context) {
  return (
    <nav
      className={"wrap modules " + (page !== "home" ? "three" : "")}
      aria-label={t.guides}
      id="guides"
    >
      {products.map((key, i) => {
        const Icon = icons[key]
        return key === page ? null : (
          <a key={key} href={paths[lang][key]}>
            <span className={"module-icon mi" + i}>
              <Icon />
            </span>
            <span>
              <b>Sayla {names[key]}</b>
              <small>{t.labels[i]}</small>
            </span>
            <ArrowUpRight className="up" />
          </a>
        )
      })}
    </nav>
  )
}

function Solutions({ t, lang }: Context) {
  return (
    <section id="solutions" className="band">
      <div className="wrap block">
        <div className="kicker">{t.sectors}</div>
        <h2>{t.connected}</h2>
        <p className="body">{t.connectedBody}</p>
        <Tabs defaultValue={0} className="sectors">
          <TabsList variant="line" aria-label={t.sectors}>
            {t.sectorTitles.map((name, i) => (
              <TabsTrigger key={name} value={i}>
                {name}
              </TabsTrigger>
            ))}
          </TabsList>
          {t.sectorTitles.map((name, i) => {
            const id = (["till", "flow", "shop", "api"] as const)[i]!
            return (
              <TabsContent value={i} key={name}>
                <figure>
                  <img
                    src={"/assets/" + photos[i] + ".webp"}
                    alt={t.photos[i]}
                    loading="lazy"
                  />
                  <span aria-hidden="true" className="sector-index">
                    0{i + 1} / 04
                  </span>
                </figure>
                <div>
                  <h3>{name}</h3>
                  <p>{t.sectorBodies[i]}</p>
                  <a className="plain" href={paths[lang][id]}>
                    Sayla {names[id]} <ArrowRight />
                  </a>
                </div>
              </TabsContent>
            )
          })}
        </Tabs>
      </div>
    </section>
  )
}
function Questions({ t }: { t: Text }) {
  return (
    <section className="wrap questions block" id="questions">
      <div>
        <h2>{t.faq}</h2>
        <div className="trust">
          <ShieldCheck />
          <b>{t.privacy}</b>
          <p>{t.privateText}</p>
        </div>
      </div>
      <div>
        {t.questions.map(([q, a]) => (
          <details key={q}>
            <summary>
              {q}
              <Plus />
            </summary>
            <p>{a}</p>
          </details>
        ))}
      </div>
    </section>
  )
}
function Guide({ t, lang, page, guides }: Context & { page: Product }) {
  const data = guides[page]
  const Icon = icons[page]
  return (
    <>
      <article className="wrap guide">
        <nav aria-label={t.guides}>
          <a href={paths[lang].home}>
            <ArrowLeft />
            {t.home}
          </a>
          <ChevronRight />
          Sayla {names[page]}
        </nav>
        <div className="guide-heading">
          <div className="kicker">
            <Icon />
            Sayla {names[page]}
          </div>
          <h1>{data.title}</h1>
          <p className="body">{data.description}</p>
        </div>
        {page === "api" ? (
          <IntegrationGuide lang={lang} flow={paths[lang].flow} />
        ) : (
          <div className="guide-body">
            <div>
              {guides[page].steps.map(([question, answer]) => (
                <section key={question}>
                  <h2>{question}</h2>
                  <p>{answer}</p>
                </section>
              ))}
            </div>
            <aside>
              <h3>{t.example}</h3>
              <p>{guides[page].example}</p>
              <h3>{t.note}</h3>
              <p>{guides[page].limitation}</p>
              <a href={paths[lang].home + "#demo"} className="plain">
                {t.try}
                <ArrowRight />
              </a>
            </aside>
          </div>
        )}
      </article>
      <h2 className="wrap related">{t.related}</h2>
    </>
  )
}
function Footer({ t, lang }: Context) {
  const env = process.env
  const email = contactEmail(env.NEXT_PUBLIC_CONTACT_EMAIL)
  const apps = appLinks(env)
  const home = paths[lang].home
  return (
    <>
      <section className="wrap contact" id="contact">
        <h2>{t.contactTitle}</h2>
        <p>{t.contactText}</p>
        <a
          className={primary}
          href={"mailto:" + email + "?subject=" + encodeURIComponent(t.subject)}
        >
          <Mail />
          {t.demo}
        </a>
        <a className="email" href={"mailto:" + email}>
          {email}
        </a>
      </section>
      <footer className="wrap">
        <div>
          <Logo home={home} />
          <p>© 2026 Sayla</p>
        </div>
        <nav aria-label={t.products}>
          <b>{t.products}</b>
          {products.map((id) => (
            <a key={id} href={paths[lang][id]}>
              Sayla {names[id]}
            </a>
          ))}
        </nav>
        <nav aria-label={t.resources}>
          <b>{t.resources}</b>
          <a href={paths[lang].api}>{t.integration}</a>
          <a href={home + "#solutions"}>{t.solutions}</a>
          <a href={home + "#glass"}>Sayla Glass</a>
          <a href={home + "#questions"}>{t.faq}</a>
          <a href="https://investors.justsayla.com/" rel="noreferrer">
            {t.investorRoom}
            <ArrowUpRight />
          </a>
          <a href="#contact">{t.contact}</a>
        </nav>
        <nav aria-label={t.signin}>
          <b>{t.signin}</b>
          {Object.entries(apps).map(([key, url]) => (
            <a key={key} href={url}>
              {key === "shop" ? t.visit : key[0]!.toUpperCase() + key.slice(1)}
              <ArrowUpRight />
            </a>
          ))}
        </nav>
      </footer>
    </>
  )
}

function details(locale: Lang, page: Page) {
  const { landing, product } = messages[locale]
  if (page === "home") return landing
  return {
    title: "Sayla " + names[page] + " | " + product[page].title,
    description: product[page].description,
  }
}

export async function Landing({
  locale,
  page = "home",
}: {
  locale: Lang
  page?: Page
}) {
  setRequestLocale(locale)
  const { copy: t, tour, product: guides } = messages[locale]
  const ctx = { t, lang: locale, page, guides }
  const nonce = (await headers()).get("x-nonce") ?? undefined
  return (
    <>
      <script
        type="application/ld+json"
        nonce={nonce}
        dangerouslySetInnerHTML={{
          __html: structuredData(locale, page, details(locale, page)),
        }}
      />
      <Header t={t} lang={locale} page={page} />
      <main id="main">
        {page === "home" ? (
          <>
            <Journey t={t} lang={locale} tour={tour} />
            <Solutions {...ctx} />
            <Products {...ctx} />
            <Questions t={t} />
          </>
        ) : (
          <>
            <Guide {...ctx} page={page} />
            <Products {...ctx} />
          </>
        )}
      </main>
      <Footer {...ctx} />
    </>
  )
}
type GuideProps = { params: Promise<{ guide: string }> }
async function product({ params }: GuideProps) {
  const { guide } = await params
  return products.find((id) => id === guide) ?? notFound()
}

export function guidePage(locale: Lang) {
  return {
    async generateMetadata(props: GuideProps) {
      const page = await product(props)
      return pageMetadata(locale, details(locale, page), noindex(), page)
    },
    async Page(props: GuideProps) {
      return <Landing locale={locale} page={await product(props)} />
    },
  }
}
