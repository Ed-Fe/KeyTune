package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class CatalogRegionsTest {
    @Test
    fun podcastsFollowTheRadioCountryAsItChanges() {
        assertEquals("BR", CatalogRegions.podcasts("", CatalogRegions.radio("br", "US")))
        assertEquals("PT", CatalogRegions.podcasts("", CatalogRegions.radio("PT", "US")))
    }

    @Test
    fun explicitPodcastCountryOverridesTheRadioCountry() {
        assertEquals("US", CatalogRegions.podcasts("us", CatalogRegions.radio("BR", "PT")))
    }

    @Test
    fun bothCatalogsFallBackToTheDeviceCountryWithoutASelection() {
        assertEquals("US", CatalogRegions.podcasts(null, CatalogRegions.radio(null, "us")))
        assertEquals("", CatalogRegions.podcasts("", CatalogRegions.radio("", "")))
    }
}
