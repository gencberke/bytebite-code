import { Button } from '@/components/ui/button'
import { Component, type ReactNode } from 'react'

// Do not display provider output, stack traces or raw transport errors on a failed render.
export class ClearBoundary extends Component<{ children: ReactNode }> {
  state = { failed: false }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  render() {
    return this.state.failed ? (
      <main className="bb-scroll">
        <div className="bb-center">
          <h1>Remote needs to reopen</h1>
          <p className="bb-muted">Check the latest session state before resending any work.</p>
          <Button variant="outline" onClick={() => location.reload()}>
            Reopen
          </Button>
        </div>
      </main>
    ) : (
      this.props.children
    )
  }
}
