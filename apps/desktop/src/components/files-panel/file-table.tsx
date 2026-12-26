export function FileTable({ rows, truncated }: { rows: string[][]; truncated: boolean }) {
  return (
    <div className="flex size-full flex-col">
      {truncated && (
        <p role="status" className="px-3 py-2 text-xs text-muted-foreground">
          Showing the first {rows.length.toLocaleString('en-US')} rows.
        </p>
      )}
      <div data-table-viewport="" tabIndex={0} className="min-h-0 flex-1 overflow-auto">
        <table className="w-full border-separate border-spacing-0 text-left text-xs tabular-nums">
          <tbody>
            {rows.map((row, index) => (
              <tr key={index} className="hover:bg-accent">
                <th
                  scope="row"
                  className="sticky left-0 w-8 border-b border-border bg-editor-surface px-2 py-1.5 text-right font-normal text-muted-foreground"
                >
                  {index + 1}
                </th>
                {row.map((value, column) => (
                  <td
                    key={column}
                    className="max-w-80 border-b border-l border-border px-3 py-1.5 whitespace-pre-wrap break-words"
                  >
                    {value}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}
