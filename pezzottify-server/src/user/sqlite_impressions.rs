impl user_store::ImpressionStore for SqliteUserStore {
    fn record_impression(
        &self,
        item_id: &str,
        item_type: crate::search::HashedItemType,
        source: crate::search::ImpressionSource,
        date: i64,
    ) -> Result<bool> {
        let start = Instant::now();
        let type_str = impression_type_str(item_type);
        let device_id = source.device_id.map(|id| id as i64).unwrap_or(-1);
        let user_id = source.user_id as i64;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let user_count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM item_impression_events WHERE user_id = ?1 AND date = ?2",
            params![user_id, date],
            |row| row.get(0),
        )?;
        let device_count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM item_impression_events
             WHERE user_id = ?1 AND device_id = ?2 AND date = ?3",
            params![user_id, device_id, date],
            |row| row.get(0),
        )?;
        if user_count >= IMPRESSION_USER_DAILY_BUDGET || device_count >= IMPRESSION_DEVICE_DAILY_BUDGET
        {
            record_db_query("record_impression", start.elapsed());
            return Ok(false);
        }
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO item_impression_events
             (user_id, device_id, item_id, item_type, date) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![user_id, device_id, item_id, type_str, date],
        )?;
        if inserted > 0 {
            tx.execute(
                "INSERT INTO item_impressions (item_id, item_type, date, impression_count)
                 VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT(item_id, item_type, date)
                 DO UPDATE SET impression_count = impression_count + 1",
                params![item_id, type_str, date],
            )?;
        }
        tx.commit()?;
        record_db_query("record_impression", start.elapsed());
        Ok(inserted > 0)
    }

    fn impression_totals(
        &self,
        min_date: i64,
    ) -> Result<HashMap<(String, crate::search::HashedItemType), u64>> {
        let start = Instant::now();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT item_id, item_type, SUM(impression_count)
             FROM item_impressions WHERE date >= ?1
             GROUP BY item_id, item_type",
        )?;
        let mut totals = HashMap::new();
        let rows = stmt.query_map([min_date], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (item_id, item_type, total) = row?;
            if let Some(item_type) = impression_type(&item_type) {
                totals.insert((item_id, item_type), total.max(0) as u64);
            }
        }
        record_db_query("impression_totals", start.elapsed());
        Ok(totals)
    }

    fn prune_impressions(&self, before_date: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM item_impression_events WHERE date < ?1",
            [before_date],
        )?;
        Ok(conn.execute("DELETE FROM item_impressions WHERE date < ?1", [before_date])?)
    }

    fn import_impressions(&self, impressions: &crate::search::LegacyImpressions) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut daily = tx.prepare(
                "INSERT OR IGNORE INTO item_impressions (item_id, item_type, date, impression_count)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for row in &impressions.daily {
                daily.execute(params![row.item_id, row.item_type, row.date, row.count])?;
            }
            let mut events = tx.prepare(
                "INSERT OR IGNORE INTO item_impression_events
                 (user_id, device_id, item_id, item_type, date) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for row in &impressions.events {
                events.execute(params![
                    row.user_id,
                    row.device_id,
                    row.item_id,
                    row.item_type,
                    row.date
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

fn impression_type_str(item_type: crate::search::HashedItemType) -> &'static str {
    match item_type {
        crate::search::HashedItemType::Artist => "artist",
        crate::search::HashedItemType::Album => "album",
        crate::search::HashedItemType::Track => "track",
    }
}

fn impression_type(value: &str) -> Option<crate::search::HashedItemType> {
    match value {
        "artist" => Some(crate::search::HashedItemType::Artist),
        "album" => Some(crate::search::HashedItemType::Album),
        "track" => Some(crate::search::HashedItemType::Track),
        _ => None,
    }
}
