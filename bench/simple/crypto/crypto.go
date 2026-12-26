package main

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"math"
	"strings"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func uuidv4() string {
	var b [16]byte
	rand.Read(b[:])
	b[6] = (b[6] & 0x0f) | 0x40
	b[8] = (b[8] & 0x3f) | 0x80
	return fmt.Sprintf("%08x-%04x-%04x-%04x-%012x", b[0:4], b[4:6], b[6:8], b[8:10], b[10:16])
}

func benchCrypto() {
	buf4k := []byte(strings.Repeat("0123456789abcdef", 256))
	msg256 := []byte(strings.Repeat("hmac-benchmark-message-012345678", 8))
	key := []byte("super-secret-benchmark-key-32byt")
	errors := 0

	t0 := time.Now()
	for i := 0; i < 5000; i++ {
		h := sha256.Sum256(buf4k)
		if len(h) != 32 {
			errors++
		}
	}
	t1 := time.Now()
	for i := 0; i < 5000; i++ {
		mac := hmac.New(sha256.New, key)
		mac.Write(msg256)
		if len(mac.Sum(nil)) != 32 {
			errors++
		}
	}
	t2 := time.Now()
	for i := 0; i < 10000; i++ {
		if len(uuidv4()) != 36 {
			errors++
		}
	}
	t3 := time.Now()

	shaMs := float64(t1.Sub(t0).Nanoseconds()) / 1e6
	hmacMs := float64(t2.Sub(t1).Nanoseconds()) / 1e6
	uuidMs := float64(t3.Sub(t2).Nanoseconds()) / 1e6
	totalMs := float64(t3.Sub(t0).Nanoseconds()) / 1e6
	b, _ := json.Marshal(map[string]any{
		"bench": "crypto", "ops": 20000, "errors": errors,
		"elapsed_ms":  round2(totalMs),
		"sha256_mb_s": round2(((5000.0 * 4096.0) / (1024.0 * 1024.0)) * (1000.0 / shaMs)),
		"hmac_ops_s":  round2(5000.0 * 1000.0 / hmacMs),
		"uuid_ops_s":  round2(10000.0 * 1000.0 / uuidMs),
	})
	fmt.Println(string(b))
}


func main() {
	benchCrypto()
}
