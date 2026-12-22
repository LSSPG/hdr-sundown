# HDR Sundown

[English](README.en.md)

Parsec으로 접속하면 HDR을 끄고, 연결이 끊기면 다시 켜는 Windows 프로그램입니다.

## 설치

1. 접속을 받는 PC에서 [HdrSundown.exe](https://github.com/LSSPG/hdr-sundown/releases/latest/download/HdrSundown.exe)를 내려받습니다.
2. 실행하고 "예"를 누릅니다.

"Windows의 PC 보호" 창이 뜨면 추가 정보 > 실행을 누르세요. 설치 후에는 로그인할 때 자동으로 시작됩니다.

## 설정

작업 표시줄의 해 아이콘을 클릭합니다. 접속 중에는 달 아이콘으로 바뀝니다.

- 일시 중지
- Windows 시작 시 자동 실행
- 연결이 끊긴 뒤 HDR을 켜기까지 걸리는 시간 (3~60초)
- 아이콘 숨기기 (시작 메뉴에서 HDR Sundown을 실행하면 다시 보입니다)
- 동작 기록 보기
- 제거

## 빌드

```
cargo build --release
```

[MIT](LICENSE)
