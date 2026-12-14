"use client"

import * as React from "react"
import { useTranslations } from "next-intl"
import { useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "@sayla/api-client/auth"
import {
  getTillUsersListQueryKey,
  useTillUsersCreate,
  useTillUsersList,
  useTillUsersUpdate,
} from "@sayla/api-client/endpoints/till"
import { usersList } from "@sayla/api-client/endpoints/users"
import type { MemberResource, TillUserResource } from "@sayla/api-client/model"
import { ApiError, fieldErrors } from "@sayla/ui/components/api-error"
import { Button } from "@sayla/ui/components/button"
import { ConfirmDialog } from "@sayla/ui/components/confirm-dialog"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@sayla/ui/components/dialog"
import { Input } from "@sayla/ui/components/input"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@sayla/ui/components/table"
import { useRights } from "@/lib/can"
import { Field, selectClass } from "@/components/field"
import { CardState, ListCard, ListSkeleton } from "@/components/list"
import { StatusBadge } from "@/components/status-badge"
import { Done, Empty, LoadError, useDone } from "@/components/states"

export default function TillUsersPage() {
  const t = useTranslations()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const queryClient = useQueryClient()
  const { may } = useRights()
  const canLink = may("workspace.list")
  const users = useTillUsersList(workspaceId, {
    query: { enabled: Boolean(workspaceId) },
  })
  const refresh = () =>
    queryClient.invalidateQueries({
      queryKey: getTillUsersListQueryKey(workspaceId),
    })
  const done = useDone()
  const update = useTillUsersUpdate({
    mutation: { onMutate: done.clear, onSuccess: refresh },
  })

  const columns = [{ label: t("appKeys.name") }, { label: t("webhooks.state") }]

  return (
    <>
      <Done message={done.message} />
      <ApiError error={update.error} fallback={t("common.error")} />
      <ListCard
        query={users}
        filters={
          may("cashregister.create") && (
            <div className="ml-auto">
              <UserDialog
                link={canLink}
                onDone={() => {
                  done.show(t("done.tillUserAdded"))
                  void refresh()
                }}
              />
            </div>
          )
        }
      >
        {users.isPending ? (
          <ListSkeleton columns={columns} />
        ) : users.isError ? (
          <CardState>
            <LoadError
              error={users.error}
              onRetry={() => void users.refetch()}
            />
          </CardState>
        ) : users.data.data.length === 0 ? (
          <CardState>
            <Empty title={t("till.noUsers")} />
          </CardState>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                {columns.map((c) => (
                  <TableHead key={c.label}>{c.label}</TableHead>
                ))}
                <TableHead>
                  <span className="sr-only">{t("appKeys.actions")}</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {users.data.data.map((u) => (
                <TableRow key={u.id}>
                  <TableCell className="font-semibold">
                    {u.name}
                    {u.user_id && (
                      <span className="block text-xs font-normal text-muted-foreground">
                        {t("till.linked")}
                      </span>
                    )}
                  </TableCell>
                  <TableCell data-m="right">
                    <div className="flex flex-wrap gap-1 max-md:justify-end">
                      <StatusBadge
                        status={u.active ? "active" : "inactive"}
                        label={
                          u.active ? t("webhooks.active") : t("till.inactive")
                        }
                      />
                      {u.locked ? (
                        <StatusBadge
                          status="recalled"
                          label={t("till.locked")}
                        />
                      ) : null}
                    </div>
                  </TableCell>
                  <TableCell data-m="actions" className="max-md:col-span-full max-md:mt-2">
                    {may("cashregister.update") && (
                      <div className="flex flex-wrap justify-end gap-2">
                        {canLink && (
                          <UserDialog
                            user={u}
                            link
                            onDone={() => {
                              done.show(t("till.linkSaved", { name: u.name }))
                              void refresh()
                            }}
                          />
                        )}
                        <UserDialog
                          user={u}
                          onDone={() => {
                            done.show(t("done.pinChanged", { name: u.name }))
                            void refresh()
                          }}
                        />
                        {u.active ? (
                          <ConfirmDialog
                            trigger={t("till.deactivate")}
                            title={t("till.deactivateTitle", { name: u.name })}
                            description={t("till.deactivateText")}
                            confirm={t("till.deactivate")}
                            cancel={t("actions.cancel")}
                            busy={update.isPending}
                            onConfirm={() =>
                              update.mutate(
                                {
                                  workspace: workspaceId,
                                  user: u.id,
                                  data: { active: false },
                                },
                                {
                                  onSuccess: () =>
                                    done.show(
                                      t("done.deactivated", { name: u.name })
                                    ),
                                }
                              )
                            }
                          />
                        ) : (
                          <Button
                            variant="outline"
                            disabled={update.isPending}
                            onClick={() =>
                              update.mutate(
                                {
                                  workspace: workspaceId,
                                  user: u.id,
                                  data: { active: true },
                                },
                                {
                                  onSuccess: () =>
                                    done.show(
                                      t("done.activated", { name: u.name })
                                    ),
                                }
                              )
                            }
                          >
                            {t("till.activate")}
                          </Button>
                        )}
                      </div>
                    )}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </ListCard>
    </>
  )
}

/** Create a cashier or update one credential at a time. Never prefill PINs. */
function UserDialog({
  user,
  link,
  onDone,
}: {
  user?: TillUserResource
  link?: boolean
  onDone: () => void
}) {
  const t = useTranslations()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const [open, setOpen] = React.useState(false)
  const members = useQuery({
    queryKey: ["till-members", workspaceId],
    enabled: open && Boolean(link),
    queryFn: async ({ signal }) => {
      const active: MemberResource[] = []
      for (let page = 1; ; page++) {
        const result = await usersList(
          workspaceId,
          { page, page_size: 100 },
          undefined,
          signal
        )
        active.push(
          ...result.data.filter((member) => member.active && member.email)
        )
        if (page >= result.meta.last_page) return active
      }
    },
  })
  const done = {
    onSuccess: () => {
      onDone()
      setOpen(false)
    },
  }
  const create = useTillUsersCreate({ mutation: done })
  const update = useTillUsersUpdate({ mutation: done })
  const mutation = user ? update : create
  const errors = fieldErrors(mutation.error)
  const title = user
    ? t(link ? "till.linkFor" : "till.resetPinFor", { name: user.name })
    : t("till.newUser")

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (!o) mutation.reset()
      }}
    >
      <DialogTrigger
        render={<Button variant={user ? "outline" : "default"} />}
        aria-label={user ? title : undefined}
      >
        {user ? t(link ? "till.link" : "till.resetPin") : t("till.newUser")}
      </DialogTrigger>
      <DialogContent>
        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault()
            if (mutation.isPending || (user && link && !members.isSuccess))
              return
            const f = new FormData(e.currentTarget)
            const pin = String(f.get("pin") ?? "")
            const user_id = String(f.get("user_id") ?? "") || null
            if (
              user &&
              link &&
              (!f.has("user_id") || user_id === user.user_id)
            ) {
              setOpen(false)
              return
            }
            if (user)
              update.mutate({
                workspace: workspaceId,
                user: user.id,
                data: link ? { user_id } : { pin },
              })
            else
              create.mutate({
                workspace: workspaceId,
                data: {
                  name: String(f.get("name") ?? ""),
                  pin,
                  ...(user_id ? { user_id } : {}),
                },
              })
          }}
        >
          <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
          </DialogHeader>
          {user ? null : (
            <Field id="tu-name" label={t("appKeys.name")} errors={errors.name}>
              <Input name="name" required />
            </Field>
          )}
          {link &&
            (members.isError ? (
              <LoadError
                error={members.error}
                onRetry={() => void members.refetch()}
              />
            ) : members.isPending ? (
              <p role="status">{t("common.loading")}</p>
            ) : (
              <>
                <Field
                  id="tu-member"
                  label={t("till.member")}
                  errors={errors.user_id}
                >
                  <select
                    name="user_id"
                    className={`${selectClass} w-full min-w-0`}
                    defaultValue={user?.user_id ?? ""}
                  >
                    <option value="">{t("till.pinOnly")}</option>
                    {user?.user_id &&
                      !members.data.some((m) => m.id === user.user_id) && (
                        <option disabled value={user.user_id}>
                          {t("till.unavailable")}
                        </option>
                      )}
                    {members.data.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.name} · {m.email}
                      </option>
                    ))}
                  </select>
                </Field>
                <p className="text-sm text-muted-foreground">
                  {t("till.linkHint")}
                </p>
              </>
            ))}
          {(!user || !link) && (
            <Field id="tu-pin" label={t("till.pin")} errors={errors.pin}>
              <Input
                name="pin"
                type="password"
                inputMode="numeric"
                autoComplete="new-password"
                required
              />
            </Field>
          )}
          <ApiError error={mutation.error} fallback={t("common.error")} />
          <DialogFooter>
            <DialogClose render={<Button type="button" variant="outline" />}>
              {t("actions.cancel")}
            </DialogClose>
            <Button
              type="submit"
              disabled={
                mutation.isPending ||
                Boolean(
                  link && (members.isPending || (user && members.isError))
                )
              }
            >
              {t("actions.save")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
