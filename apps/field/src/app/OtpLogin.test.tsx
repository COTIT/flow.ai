import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'

const request = vi.fn()
const verify = vi.fn()
const success = vi.fn()
vi.mock('@verzo/api-client/endpoints/farm-logins', () => ({
  farmLoginsRequestOtp: (input: unknown) => request(input),
  farmLoginsVerifyOtp: (input: unknown) => verify(input),
}))

const { OtpLogin } = await import('@/app/OtpLogin')
const { default: i18n } = await import('@/i18n')

beforeEach(async () => {
  await i18n.changeLanguage('en')
  request.mockReset().mockResolvedValue(undefined)
  verify.mockReset().mockResolvedValue({ data: { access_token: 'test-token' } })
  success.mockReset().mockResolvedValue(undefined)
})

test('a pasted sign-in code preserves leading zeroes and completes the ordinary login flow', async () => {
  const user = userEvent.setup()
  render(<OtpLogin onSuccess={success} />)
  await user.click(screen.getByRole('button', { name: 'Sign in by text message' }))
  await user.type(screen.getByLabelText('Registered farmer phone number'), '0712 345 678')
  await user.click(screen.getByRole('button', { name: 'Send code' }))
  expect(request).toHaveBeenCalledWith({ phone: '+255712345678' })
  expect(screen.getByRole('status')).toHaveTextContent(/If this phone can sign in/)
  const input = screen.getByLabelText('6-digit sign-in code')
  expect(input).toHaveAttribute('autocomplete', 'one-time-code')
  expect(input).toHaveFocus()
  await user.paste('001234')
  await user.keyboard('{Enter}')
  await waitFor(() => expect(success).toHaveBeenCalledWith({ access_token: 'test-token' }))
  expect(verify).toHaveBeenCalledWith({ phone: '+255712345678', code: '001234' })
})

test('an invalid code can be retried without revealing whether the account exists', async () => {
  const user = userEvent.setup()
  render(<OtpLogin onSuccess={success} />)
  await user.click(screen.getByRole('button', { name: 'Sign in by text message' }))
  await user.click(screen.getByRole('button', { name: 'Send code' }))
  expect(request).not.toHaveBeenCalled()
  await user.type(screen.getByLabelText('Registered farmer phone number'), '0712345678')
  await user.click(screen.getByRole('button', { name: 'Send code' }))
  verify.mockRejectedValueOnce({ response: { status: 401 } })
  await user.type(screen.getByLabelText('6-digit sign-in code'), '999999')
  await user.click(screen.getByRole('button', { name: 'Sign in' }))
  expect(screen.getByRole('alert')).toHaveTextContent('That code is invalid or expired.')
  expect(success).not.toHaveBeenCalled()
  await user.click(screen.getByRole('button', { name: /Change number/ }))
  expect(screen.getByLabelText('Registered farmer phone number')).toHaveValue('0712345678')
  expect(screen.getByLabelText('Registered farmer phone number')).toHaveFocus()
  await user.click(screen.getByRole('button', { name: 'Close' }))
  expect(screen.getByRole('button', { name: 'Sign in by text message' })).toHaveFocus()
})
