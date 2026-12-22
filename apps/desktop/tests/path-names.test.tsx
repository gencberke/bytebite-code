import assert from 'node:assert/strict'
import test from 'node:test'
import { fileNameOf, pathParts } from '../src/lib/path-names'
import { RealAttachments } from '../src/real-source/attachment-source'

test('a file is named by its last name in workspace, POSIX and Windows paths', () => {
  assert.equal(fileNameOf('src/lib/path-names.ts'), 'path-names.ts')
  assert.equal(fileNameOf('README.md'), 'README.md')
  assert.equal(fileNameOf('/Users/me/work/updated.txt'), 'updated.txt')
  assert.equal(fileNameOf('C:\\Temp\\work\\updated.txt'), 'updated.txt')
  assert.equal(fileNameOf('c:/Temp/work/updated.txt'), 'updated.txt')
  assert.equal(fileNameOf('C:\\Temp/work\\updated.txt'), 'updated.txt')
  assert.equal(fileNameOf('\\\\server\\share\\a.txt'), 'a.txt')
  assert.equal(fileNameOf('\\\\server\\share/folder/a.txt'), 'a.txt')
})

test('a trailing separator or a root alone names no file beyond the last name', () => {
  assert.equal(fileNameOf('src/components/'), 'components')
  assert.equal(fileNameOf('C:\\Users\\me\\project\\'), 'project')
  assert.equal(fileNameOf('\\\\server\\share\\folder\\'), 'folder')
  for (const root of ['', '/', 'C:\\', 'C:/', '\\\\server\\share', '\\\\server\\share\\']) {
    assert.equal(fileNameOf(root), '', JSON.stringify(root))
  }
})

test('a backslash outside the Windows path shape stays part of the name', () => {
  assert.equal(fileNameOf('/tmp/report\\final.txt'), 'report\\final.txt')
  assert.equal(fileNameOf('docs\\images\\chart.png'), 'docs\\images\\chart.png')
  assert.equal(fileNameOf('notes/a\\b.md'), 'a\\b.md')
})

test('the folder part and the name rejoin to the path with the separator between them', () => {
  assert.deepEqual(pathParts('src/lib/path-names.ts'), { folder: 'src/lib', separator: '/', name: 'path-names.ts' })
  assert.deepEqual(pathParts('README.md'), { folder: '', separator: '', name: 'README.md' })
  assert.deepEqual(pathParts('/Users/me/a.txt'), { folder: '/Users/me', separator: '/', name: 'a.txt' })
  assert.deepEqual(pathParts('C:\\Temp/work\\a.txt'), { folder: 'C:\\Temp/work', separator: '\\', name: 'a.txt' })
  assert.deepEqual(pathParts('D:/work/a.txt'), { folder: 'D:/work', separator: '/', name: 'a.txt' })
  assert.deepEqual(pathParts('\\\\server\\share\\a.txt'), {
    folder: '\\\\server\\share',
    separator: '\\',
    name: 'a.txt'
  })
  assert.deepEqual(pathParts('/tmp/report\\final.txt'), { folder: '/tmp', separator: '/', name: 'report\\final.txt' })
  assert.deepEqual(pathParts('docs\\chart.png'), { folder: '', separator: '', name: 'docs\\chart.png' })
  assert.deepEqual(pathParts(''), { folder: '', separator: '', name: '' })
})

test('a dropped Windows file is named by its file name while it is prepared and after it fails', async () => {
  let fail: (error: Error) => void = () => assert.fail('the attachment is being prepared')
  let preparing = () => undefined as void
  const prepared = new Promise<void>((resolve) => (preparing = resolve))
  const attachments = new RealAttachments(
    {
      pick: async () => [],
      listenDrag: async () => () => undefined,
      prepare: () =>
        new Promise((_resolve, reject) => {
          fail = reject
          preparing()
        }),
      remove: async () => undefined,
      readDraft: async () => assert.fail('nothing is read back'),
      listSent: async () => assert.fail('nothing is listed'),
      readMessage: async () => assert.fail('nothing is read back'),
      readQueue: async () => assert.fail('nothing is read back')
    },
    () => 'attachment',
    { create: async () => assert.fail('no thumbnail is made'), revoke: () => undefined }
  )
  const target = { kind: 'draft', id: 'draft' } as const
  attachments.paths(target, 'drop', ['C:\\Users\\me\\Documents\\Report Q3.pdf'])
  assert.deepEqual(
    attachments.draft(target).map(({ name, status }) => ({ name, status })),
    [{ name: 'Report Q3.pdf', status: 'preparing' }]
  )
  await prepared
  fail(new Error('The file is no longer there.'))
  await new Promise((resolve) => setImmediate(resolve))
  assert.deepEqual(
    attachments.draft(target).map(({ name, status }) => ({ name, status })),
    [{ name: 'Report Q3.pdf', status: 'error' }]
  )
})
