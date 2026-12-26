package main

import (
	"fmt"
	"strconv"
	"time"
)

type ChurnRecord struct {
	ID      int
	Label   string
	Tag     string
	Payload []byte
	Score   float64
}

func benchStressMemChurn() {
	const waves = 50
	const perWave = 10000
	const total = waves * perWave
	checksum := 0
	rawPay := []byte("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")

	t0 := time.Now()
	for w := 0; w < waves; w++ {
		records := make([]*ChurnRecord, perWave)
		lookup := make(map[string]int, 2000)
		for i := 0; i < perWave; i++ {
			id := w*perWave + i
			label := "rec-" + strconv.Itoa(id)
			tag := "wave-" + strconv.Itoa(w)
			payload := make([]byte, len(rawPay))
			copy(payload, rawPay)
			records[i] = &ChurnRecord{ID: id, Label: label, Tag: tag, Payload: payload, Score: float64(id%1000) * 1.25}
			if i < 2000 {
				lookup[label] = id
			}
		}
		for q := 0; q < 4000; q++ {
			if v, ok := lookup["rec-"+strconv.Itoa(w*perWave+(q%2000))]; ok {
				checksum = (checksum + v) % 1000000007
			}
		}
		checksum = (checksum + len(records)) % 1000000007
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	errors := 0
	if checksum != 200399657 {
		errors = 1
	}
	fmt.Printf(`{"bench":"stress_mem_churn","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"checksum":%d}`+"\n",
		total, errors, elapsedMs, float64(total)*1000.0/elapsedMs, checksum)
}


func main() {
	benchStressMemChurn()
}
