// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import SettingsModal from '../components/SettingsModal.vue'
import { api } from '../api/client'
import { useTubeVault } from '../composables/useTubeVault'
import { makeKnownNetwork, makeNetworkStatus, testSettings } from './fixtures'

vi.mock('../api/client', () => ({
  api: {
    checkFirefoxAccess: vi.fn(),
    upsertKnownNetwork: vi.fn(),
    deleteKnownNetwork: vi.fn(),
    getNetworkStatus: vi.fn(),
    listKnownNetworks: vi.fn(),
    updateSettings: vi.fn(),
  },
  isTauriRuntime: () => false,
  onDownloadProgress: vi.fn(async () => () => {}),
  onDownloadStatus: vi.fn(async () => () => {}),
  onLibraryChanged: vi.fn(async () => () => {}),
  onNetworkStatusChanged: vi.fn(async () => () => {}),
  onOnlineUrlChanged: vi.fn(async () => () => {}),
}))

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(),
}))

describe('SettingsModal network rules', () => {
  beforeEach(() => {
    document.body.innerHTML = ''
    vi.clearAllMocks()
    const vault = useTubeVault()
    vault.knownNetworks.value = []
    vault.networkStatus.value = null
  })

  it('adds the current network with the selected rule type', async () => {
    const vault = useTubeVault()
    vault.networkStatus.value = makeNetworkStatus({ ssid: 'BüroWLAN', interfaceName: 'en0' })
    const saved = makeKnownNetwork({ id: 'new-1', name: 'BüroWLAN', ssid: 'BüroWLAN', allowed: false })
    vi.mocked(api.upsertKnownNetwork).mockResolvedValue(saved)
    vi.mocked(api.getNetworkStatus).mockResolvedValue(makeNetworkStatus({ ssid: 'BüroWLAN' }))
    vi.mocked(api.listKnownNetworks).mockResolvedValue([saved])

    const wrapper = mount(SettingsModal, {
      props: { settings: testSettings },
      attachTo: document.body,
    })
    await flushPromises()

    await wrapper.get('[data-testid="network-policy-mode"]').setValue('blocklist')
    expect((wrapper.get('[data-testid="network-policy-mode"]').element as HTMLSelectElement).value).toBe('blocklist')

    await wrapper.get('select[aria-label="Regeltyp"]').setValue('false')
    await wrapper.get('[data-testid="add-current-network"]').trigger('click')
    await flushPromises()

    expect(api.upsertKnownNetwork).toHaveBeenCalledTimes(1)
    const rule = vi.mocked(api.upsertKnownNetwork).mock.calls[0]![0]
    expect(rule.ssid).toBe('BüroWLAN')
    expect(rule.allowed).toBe(false)
    wrapper.unmount()
  })

  it('disables adding when the SSID is redacted and lists existing rules', async () => {
    const vault = useTubeVault()
    const redacted = makeNetworkStatus({ ssid: null, ssidRedacted: true })
    const rule = makeKnownNetwork({ id: 'rule-9', name: 'Ferienhaus', allowed: true })
    vi.mocked(api.getNetworkStatus).mockResolvedValue(redacted)
    vi.mocked(api.listKnownNetworks).mockResolvedValue([rule])
    vault.networkStatus.value = redacted
    vault.knownNetworks.value = [rule]

    const wrapper = mount(SettingsModal, {
      props: { settings: testSettings },
      attachTo: document.body,
    })
    await flushPromises()

    expect(wrapper.get('[data-testid="ssid-redacted-hint"]').text()).toContain('macOS verbirgt die SSID')
    expect(wrapper.get('[data-testid="add-current-network"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[data-testid="known-networks-list"]').text()).toContain('Ferienhaus')

    vi.mocked(api.upsertKnownNetwork).mockResolvedValue({ ...rule, allowed: false })
    await wrapper.get('[data-testid="toggle-network-rule"]').trigger('click')
    await flushPromises()
    expect(api.upsertKnownNetwork).toHaveBeenCalledWith(expect.objectContaining({ id: 'rule-9', allowed: false }))

    vi.mocked(api.deleteKnownNetwork).mockResolvedValue()
    await wrapper.get('[data-testid="delete-network-rule"]').trigger('click')
    await flushPromises()
    expect(api.deleteKnownNetwork).toHaveBeenCalledWith('rule-9')
    wrapper.unmount()
  })
})
