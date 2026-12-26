import {
  FileDocumentIcon,
  ImageSquareIcon,
  PlaySmIcon,
  GridIcon,
  ArchiveIcon,
  CodeSquareSlashIcon,
  SoundOnIcon
} from '@/components/ui/icons'

export function fileGlyph(name: string) {
  const extension = name.split('.').at(-1)?.toLowerCase() ?? ''
  if (/^(png|jpe?g|gif|webp|svg|apng)$/.test(extension)) return ImageSquareIcon
  if (/^(mp4|mov|m4v|webm|ogv)$/.test(extension)) return PlaySmIcon
  if (/^(wav|mp3|m4a|ogg|opus|flac|aac)$/.test(extension)) return SoundOnIcon
  if (/^(xlsx|csv|tsv)$/.test(extension)) return GridIcon
  if (/^(zip|jar|epub)$/.test(extension)) return ArchiveIcon
  if (/^(js|jsx|ts|tsx|py|rs|go|json|css|html|java|cpp|sh)$/.test(extension)) return CodeSquareSlashIcon
  return FileDocumentIcon
}

export function fileSuffix(name: string) {
  return name.match(/^.+(\.[a-z0-9]{1,10})$/i)?.[1]
}
